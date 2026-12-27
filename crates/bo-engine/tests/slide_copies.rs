//! A copied slide shares nothing that can be edited with its original: charts, diagrams,
//! embedded workbooks, comments and notes have parts of their own (ECMA-376 Part 1, §13.3, §14.2),
//! also after saving, by Duplicate and by copy and paste in the deck and into another one.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_opc::{Limits, Package};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let v: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(v["error"].is_null(), "{cmd}: {}", v["error"]);
    v
}

fn opened(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(bytes, "x.pptx").unwrap();
    e
}

fn corpus(name: &str) -> Vec<u8> {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::fs::read(format!("{dir}/../../tests/corpus/slide/{name}")).unwrap()
}

/// A diagram, a chart, a workbook, a comment and notes on the first slide.
fn full_slide() -> Vec<u8> {
    let mut e = opened(&corpus("slide-smartart-data-process.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    run(&mut e, &json!({ "cmd": "insertChart", "kind": "column" }));
    run(
        &mut e,
        &json!({ "cmd": "oleInsert", "cells": [["1", "2"]] }),
    );
    run(
        &mut e,
        &json!({ "cmd": "addComment", "text": "First", "author": "Reviewer", "date": "2026-12-27T08:00:00.000" }),
    );
    run(
        &mut e,
        &json!({ "cmd": "setNotes", "slide": 0, "text": "Notes to keep" }),
    );
    e.save_pptx().unwrap()
}

/// The parts slide `i` (its place in the deck) leads to and what those lead to, by the last
/// segment of their kind; every one is there.
fn parts_of(bytes: &[u8], i: usize) -> BTreeSet<(String, String)> {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    let e = opened(bytes);
    let mut out = BTreeSet::new();
    let mut open = vec![(
        e.presentation().unwrap().slides[i].info.part_name.clone(),
        0,
    )];
    while let Some((from, depth)) = open.pop() {
        let Some(rels) = pkg.part(&bo_opc::rels_part_name(&from)) else {
            continue;
        };
        for r in bo_opc::parse_relationships(&rels.data, &from).unwrap() {
            if r.mode != bo_opc::TargetMode::Internal {
                continue;
            }
            let kind = r.rel_type.rsplit('/').next().unwrap().to_owned();
            if matches!(kind.as_str(), "slideLayout" | "slide" | "notesMaster") {
                continue;
            }
            let to = bo_opc::resolve_target(&from, &r.target);
            assert!(pkg.part(&to).is_some(), "{from} -> {to}");
            if out.insert((kind, to.clone())) && depth < 4 {
                open.push((to, depth + 1));
            }
        }
    }
    out
}

/// The two slides have the same kinds of parts, and only pictures and clips are the same ones.
fn apart(bytes: &[u8], a: usize, b: usize) {
    let (a, b) = (parts_of(bytes, a), parts_of(bytes, b));
    let kinds = |s: &BTreeSet<(String, String)>| -> BTreeSet<String> {
        // An edited object has a new picture beside its old one.
        s.iter()
            .map(|(k, _)| k.clone())
            .filter(|k| k != "image")
            .collect()
    };
    assert_eq!(kinds(&a), kinds(&b));
    for (kind, name) in a.intersection(&b) {
        assert!(
            matches!(kind.as_str(), "image" | "video" | "audio" | "media"),
            "{kind} {name} is shared"
        );
    }
}

/// What a slide says in its chart, diagram, workbook, comments and notes.
fn facts(e: &mut Engine, slide: usize) -> Vec<Value> {
    let r = run(e, &json!({ "cmd": "goTo", "slide": slide }));
    let mut out = vec![
        r["notes"].clone(),
        run(e, &json!({ "cmd": "commentList" }))["comments"].clone(),
    ];
    let mut ids = Vec::new();
    bo_pptx::visit(
        &e.presentation().unwrap().slides[slide].data.shapes,
        &mut |n| {
            if let bo_model::slide::ShapeNode::Frame(f) = n {
                ids.push(f.nv.id);
            }
        },
    );
    for id in ids {
        let r = run(e, &json!({ "cmd": "select", "ids": [id] }));
        out.push(json!([r["chart"]["data"], r["smartart"]["items"]]));
        if let Ok(v) = e.slide_command_json(&json!({ "cmd": "oleInfo", "cells": true }).to_string())
        {
            let v: Value = serde_json::from_str(&v).unwrap();
            out.push(v["ole"]["cells"].clone());
        }
    }
    out
}

/// Edits the chart, diagram, workbook, comments and notes of a slide.
fn edit(e: &mut Engine, slide: usize) {
    run(e, &json!({ "cmd": "goTo", "slide": slide }));
    let mut ids = Vec::new();
    bo_pptx::visit(
        &e.presentation().unwrap().slides[slide].data.shapes,
        &mut |n| {
            if let bo_model::slide::ShapeNode::Frame(f) = n {
                ids.push(f.nv.id);
            }
        },
    );
    let (mut charts, mut diagrams, mut books) = (0, 0, 0);
    for id in ids {
        let r = run(e, &json!({ "cmd": "select", "ids": [id] }));
        if !r["chart"].is_null() {
            let mut data = r["chart"]["data"].clone();
            data["series"][0]["values"][0] = json!(77.5);
            run(e, &json!({ "cmd": "setChart", "data": data }));
            charts += 1;
        } else if !r["smartart"].is_null() {
            run(
                e,
                &json!({ "cmd": "setSmartArtNodeText", "node": 0, "text": "Changed" }),
            );
            diagrams += 1;
        } else {
            run(e, &json!({ "cmd": "oleEdit", "cells": [["8", "9"]] }));
            books += 1;
        }
    }
    assert_eq!((charts, diagrams, books), (1, 1, 1));
    run(
        e,
        &json!({ "cmd": "addComment", "text": "On the copy", "author": "Second", "date": "2026-12-27T09:00:00.000" }),
    );
    run(
        e,
        &json!({ "cmd": "setNotes", "slide": slide, "text": "Other notes" }),
    );
}

/// The copy at `copy` is like the original in `from` and stays apart from it.
fn check(e: &mut Engine, copy: usize, from: &[Value], original: Option<usize>, name: &str) {
    assert_eq!(facts(e, copy), from, "{name}");
    edit(e, copy);
    let changed = facts(e, copy);
    assert!(
        changed
            .iter()
            .zip(from)
            .all(|(a, b)| a != b || a.is_null() || a == &json!([null, null])),
        "{name}"
    );
    let saved = e.save_pptx().unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_COPIES") {
        std::fs::write(format!("{dir}/{name}.pptx"), &saved).unwrap();
    }
    let mut back = opened(&saved);
    assert_eq!(facts(&mut back, copy), changed, "{name}: saved");
    if let Some(o) = original {
        assert_eq!(facts(e, o), from, "{name}: the original");
        assert_eq!(facts(&mut back, o), from, "{name}: the original, saved");
        apart(&saved, o, copy);
    }
}

fn sources() -> Vec<Vec<u8>> {
    let mut all = vec![full_slide()];
    // A deck of the reference app, for a look at the results in it.
    if let Ok(p) = std::env::var("BO_COPY_DECK") {
        all.push(std::fs::read(p).unwrap());
    }
    all
}

#[test]
fn a_duplicated_slide_is_its_own() {
    for (k, bytes) in sources().iter().enumerate() {
        let mut e = opened(bytes);
        let want = facts(&mut e, 0);
        run(&mut e, &json!({ "cmd": "duplicateSlide", "index": 0 }));
        check(&mut e, 1, &want, Some(0), &format!("duplicate-{k}"));
    }
}

#[test]
fn a_slide_pasted_in_its_deck_is_its_own() {
    for (k, bytes) in sources().iter().enumerate() {
        let mut e = opened(bytes);
        let want = facts(&mut e, 0);
        run(&mut e, &json!({ "cmd": "copySlides", "indices": [0] }));
        run(&mut e, &json!({ "cmd": "paste" }));
        run(&mut e, &json!({ "cmd": "paste" }));
        check(&mut e, 1, &want, Some(0), &format!("paste-{k}"));
        assert_eq!(facts(&mut e, 2), want, "the second copy");
        apart(&e.save_pptx().unwrap(), 1, 2);
    }
}

#[test]
fn a_slide_pasted_in_another_deck_brings_everything() {
    for (k, bytes) in sources().iter().enumerate() {
        let mut from = opened(bytes);
        let want = facts(&mut from, 0);
        run(&mut from, &json!({ "cmd": "copySlides", "indices": [0] }));
        let mut e = opened(&corpus("slide-text-bullets.pptx"));
        // This deck has a comment by somebody else.
        run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
        if k == 0 {
            run(
                &mut e,
                &json!({ "cmd": "addComment", "text": "Here", "author": "Third" }),
            );
        }
        let mine = facts(&mut e, 0);
        e.set_foreign_slide_clip(from.take_slide_clip().unwrap());
        run(&mut e, &json!({ "cmd": "paste", "keepSource": true }));
        run(&mut e, &json!({ "cmd": "paste", "keepSource": true }));
        check(&mut e, 1, &want, Some(2), &format!("other-{k}"));
        assert_eq!(facts(&mut e, 0), mine);
    }
}

#[test]
fn an_object_pasted_beside_its_original_has_its_own_workbook() {
    let mut e = opened(&corpus("slide-text-bullets.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "oleInsert", "cells": [["1", "2"]] }),
    );
    let id = r["selection"][0]["id"].clone();
    run(&mut e, &json!({ "cmd": "duplicate" }));
    run(&mut e, &json!({ "cmd": "oleEdit", "cells": [["8", "9"]] }));
    run(&mut e, &json!({ "cmd": "select", "ids": [id] }));
    let v = run(&mut e, &json!({ "cmd": "oleInfo", "cells": true }));
    assert_eq!(v["ole"]["cells"], json!([["1", "2"]]));
}

/// A clip is the same file for both slides, as in the reference app.
#[test]
fn a_duplicated_clip_is_still_there() {
    let mut e = opened(&corpus("slide-media-video.pptx"));
    run(&mut e, &json!({ "cmd": "duplicateSlide", "index": 0 }));
    apart(&e.save_pptx().unwrap(), 0, 1);
}
