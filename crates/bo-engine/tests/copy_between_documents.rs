//! Copy in one document, paste in another: everything of every corpus document arrives, and the
//! saved file is whole (ECMA-376 Part 2, §9: every relationship leads to a part, every id the
//! markup names is a relationship).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::{Block, Document, RunContent};
use bo_opc::{Limits, Package, TargetMode};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn cmd(e: &mut Engine, c: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&c.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{:?}", r.get("error"));
    r
}

fn corpus(name: &str) -> Vec<u8> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/doc/");
    std::fs::read(format!("{dir}{name}")).unwrap()
}

fn opened(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(bytes, "a.docx").unwrap();
    e
}

fn blank() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("b.docx").unwrap();
    e
}

fn copy_all(e: &mut Engine) -> Value {
    cmd(e, &json!({"cmd":"selectAll"}));
    cmd(e, &json!({"cmd":"copy"}))["clip"].clone()
}

fn paste(e: &mut Engine, clip: &Value, mode: Option<&str>) {
    let mut c =
        json!({"cmd":"paste","internal":clip["internal"],"html":clip["html"],"text":clip["text"]});
    if let Some(m) = mode {
        c["mode"] = json!(m);
    }
    cmd(e, &c);
}

/// How many of each kind of content the body has.
fn content(doc: &Document) -> BTreeMap<&'static str, usize> {
    fn walk(blocks: &[Block], n: &mut BTreeMap<&'static str, usize>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for c in p.runs.iter().filter(|r| r.props.del.is_none()) {
                        for c in &c.content {
                            let kind = match c {
                                RunContent::Image(i) => {
                                    if let Some(t) = i.shape.as_ref().and_then(|s| s.text.as_ref())
                                    {
                                        walk(t, n);
                                    }
                                    if i.ole.is_some() {
                                        "object"
                                    } else if i.shape.is_some() {
                                        "shape"
                                    } else if i.media.contains("/charts/") {
                                        "chart"
                                    } else if i.media.contains("/diagrams/") {
                                        "diagram"
                                    } else if i.media.contains("/shapegroups/") {
                                        "group"
                                    } else {
                                        "picture"
                                    }
                                }
                                RunContent::Markup(m) if m.xml.contains("oMath") => "equation",
                                RunContent::ControlStart(_) => "control",
                                RunContent::FootnoteRef(_) | RunContent::EndnoteRef(_) => "note",
                                RunContent::Opaque(_) => "markup",
                                _ => continue,
                            };
                            *n.entry(kind).or_default() += 1;
                        }
                    }
                }
                Block::Table(t) => {
                    *n.entry("table").or_default() += 1;
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        walk(&c.blocks, n);
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut n = BTreeMap::new();
    for s in &doc.sections {
        walk(&s.blocks, &mut n);
    }
    n
}

/// What is wrong with the package.
fn faults(bytes: &[u8]) -> Vec<String> {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    let mut out = Vec::new();
    for p in pkg.parts() {
        if p.name.contains("/_rels/") || !p.name.ends_with(".xml") {
            continue;
        }
        let rels = pkg.relationships(&p.name).unwrap();
        for r in rels.iter().filter(|r| r.mode == TargetMode::Internal) {
            let to = bo_opc::resolve_target(&p.name, &r.target);
            if pkg.part(&to).is_none() {
                out.push(format!("{}: {} -> {to}", p.name, r.id));
            }
        }
        let xml = String::from_utf8_lossy(&p.data);
        for a in [" r:id=\"", " r:embed=\"", " r:link=\"", " r:dm=\""] {
            for at in xml.split(a).skip(1) {
                let id = at.split('"').next().unwrap_or_default();
                if !id.is_empty() && rels.iter().all(|r| r.id != id) {
                    out.push(format!("{}: no relationship {id}", p.name));
                }
            }
        }
    }
    out
}

#[test]
fn everything_of_the_corpus_arrives_in_another_document() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/doc");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|f| f.unwrap().file_name().into_string().ok())
        .filter(|n| n.ends_with(".docx"))
        .collect();
    names.sort();
    let mut wrong = Vec::new();
    for name in names {
        let mut from = opened(&corpus(&name));
        let clip = copy_all(&mut from);
        let was = content(from.document().unwrap());
        for mode in [None, Some("keep")] {
            let mut to = blank();
            paste(&mut to, &clip, mode);
            let saved = to.save_docx().unwrap();
            wrong.extend(
                faults(&saved)
                    .iter()
                    .map(|f| format!("{name} {mode:?}: {f}")),
            );
            let is = content(opened(&saved).document().unwrap());
            for (k, n) in &was {
                let got = is.get(k).copied().unwrap_or(0);
                if got < *n {
                    wrong.push(format!("{name} {mode:?}: {k} {n} -> {got}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_copied_chart_and_diagram_have_parts_of_their_own() {
    for (name, part) in [
        ("r13-23-bieu-do.docx", "/word/charts/chart"),
        ("r13-22-smartart.docx", "/word/diagrams/data"),
        ("r14-19-ole-embedded-sheet.docx", "/word/embeddings/"),
    ] {
        let bytes = corpus(name);
        let count = |b: &[u8]| {
            let pkg = Package::read(b, &Limits::default()).unwrap();
            pkg.parts()
                .iter()
                .filter(|p| p.name.starts_with(part))
                .count()
        };
        let before = count(&bytes);
        assert!(before > 0, "{name}");
        let mut e = opened(&bytes);
        let clip = copy_all(&mut e);
        cmd(
            &mut e,
            &json!({"cmd":"move","motion":"docEnd","extend":false}),
        );
        paste(&mut e, &clip, None);
        let saved = e.save_docx().unwrap();
        assert_eq!(count(&saved), 2 * before, "{name}");
        assert_eq!(faults(&saved), Vec::<String>::new(), "{name}");
        cmd(&mut e, &json!({"cmd":"undo"}));
        assert_eq!(count(&e.save_docx().unwrap()), before, "{name}: undo");
        cmd(&mut e, &json!({"cmd":"redo"}));
        let again = e.save_docx().unwrap();
        assert_eq!(count(&again), 2 * before, "{name}: redo");
        assert_eq!(faults(&again), Vec::<String>::new(), "{name}: redo");
        // And again in what was saved: names only the file has are not taken twice.
        let mut e = opened(&saved);
        cmd(
            &mut e,
            &json!({"cmd":"move","motion":"docEnd","extend":false}),
        );
        paste(&mut e, &clip, None);
        let saved = e.save_docx().unwrap();
        assert_eq!(count(&saved), 3 * before, "{name}");
        assert_eq!(faults(&saved), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_picture_pasted_in_a_header_is_in_the_file() {
    let mut from = opened(&corpus("images-01-inline.docx"));
    let clip = copy_all(&mut from);
    let mut to = blank();
    cmd(
        &mut to,
        &json!({"cmd":"editHeaderFooter","page":0,"header":true}),
    );
    paste(&mut to, &clip, None);
    to.close_header_footer().unwrap();
    let saved = to.save_docx().unwrap();
    assert_eq!(faults(&saved), Vec::<String>::new());
    let again = opened(&saved);
    let doc = again.document().unwrap();
    assert!(!doc.media.is_empty());
    // One step takes all of it back.
    cmd(&mut to, &json!({"cmd":"undo"}));
    let doc = to.document().unwrap();
    assert!(doc.media.is_empty());
    assert!(doc.sections[0].headers.default.is_none());
}

#[test]
fn a_payload_of_nonsense_makes_no_broken_file() {
    let mut from = opened(&corpus("r13-23-bieu-do.docx"));
    let clip = copy_all(&mut from);
    let good: Value = serde_json::from_str(clip["internal"].as_str().unwrap()).unwrap();
    let names: Vec<String> = good["parcel"]["parts"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert!(names.iter().any(|n| n.contains("/charts/chart")));
    for n in names {
        // Gone, not what it says, or cut off.
        for bad in [Value::Null, json!("PG5vbnNlbnNl"), json!("?")] {
            let mut p = good.clone();
            if bad.is_null() {
                p["parcel"]["parts"].as_object_mut().unwrap().remove(&n);
            } else {
                p["parcel"]["parts"][&n] = bad;
            }
            let mut to = blank();
            let c = json!({"cmd":"paste","internal":p.to_string()});
            let r = cmd(&mut to, &c);
            if n.contains("/charts/chart") && n.ends_with(".xml") {
                assert!(r["leftOut"].as_u64() > Some(0), "{n}: nobody is told");
            }
            let saved = to.save_docx().unwrap();
            assert_eq!(faults(&saved), Vec::<String>::new(), "{n}");
        }
    }
}
