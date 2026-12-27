//! What a person deleted is not in the saved file, in no part of it: every text, picture, chart
//! (with the workbook in it), comment and note of a corpus file gets a word nothing else has,
//! everything is deleted, and the word is looked for in the whole package. After undo and save
//! it is back everywhere.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::{Engine, SheetEngine};
use bo_opc::{Limits, Package, Relationship, TargetMode};
use serde_json::{json, Value};

const WORD: &str = "Zqxdeleted";

fn corpus(name: &str) -> Vec<u8> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/");
    std::fs::read(format!("{dir}{name}")).unwrap()
}

fn package(bytes: &[u8]) -> Package {
    Package::read(bytes, &Limits::default()).unwrap()
}

/// Parts that belong to the file as a whole and stay when all its content is deleted.
fn stays(name: &str) -> bool {
    let all = [
        "Content_Types",
        ".rels",
        "theme",
        "tyles",
        "Master",
        "slideLayout",
        "ettings",
        "numbering",
        "fontTable",
        "customXml",
        "glossary",
        "header",
        "footer",
        "/presentation.xml",
        "/workbook.xml",
        "Props",
        "uthors",
        "persons",
        "people",
        "docProps",
        "custom",
        "externalLink",
        "vba",
    ];
    all.iter().any(|s| name.contains(s))
}

/// The package with the word in every text and at the end of every other content part.
fn marked(bytes: &[u8]) -> Vec<u8> {
    let mut p = package(bytes);
    let parts: Vec<(String, Vec<u8>)> = (p.parts().iter())
        .filter(|p| !stays(&p.name))
        .map(|p| (p.name.clone(), p.data.clone()))
        .collect();
    for (name, data) in parts {
        let data = if data.starts_with(b"PK") {
            marked(&data)
        } else if name.ends_with(".xml") {
            let mut xml = String::from_utf8(data).unwrap();
            for end in ["</w:t>", "</a:t>", "</t>", "</p:text>"] {
                xml = xml.replace(end, &format!("{WORD}{end}"));
            }
            // Parts kept byte for byte, such as charts and diagrams.
            if ["/charts/", "/diagrams/", "/drawings/"]
                .iter()
                .any(|d| name.contains(d))
            {
                xml.push_str(&format!("<!--{WORD}-->"));
            }
            xml.into_bytes()
        } else {
            [data, WORD.as_bytes().to_vec()].concat()
        };
        p.put_part(&name, data);
    }
    p.write().unwrap()
}

/// The package with a preview picture and a list of titles that have the word.
fn listed(bytes: &[u8]) -> Vec<u8> {
    let mut p = package(bytes);
    let mut rels = p.relationships("/").unwrap();
    rels.retain(|r| !r.rel_type.ends_with("/extended-properties"));
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
    let opc = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/";
    for (id, kind, target) in [
        (
            "rIdApp",
            format!("{office}extended-properties"),
            "docProps/app.xml",
        ),
        (
            "rIdPre",
            format!("{opc}thumbnail"),
            "docProps/thumbnail.jpeg",
        ),
    ] {
        rels.push(Relationship {
            id: id.into(),
            rel_type: kind,
            target: target.into(),
            mode: TargetMode::Internal,
        });
    }
    p.set_relationships("/", &rels);
    p.add_part("/docProps/thumbnail.jpeg", "image/jpeg", WORD.into())
        .unwrap();
    let app = format!("<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\"><HeadingPairs><vt:vector size=\"2\" baseType=\"variant\"><vt:variant><vt:lpstr>Titles</vt:lpstr></vt:variant><vt:variant><vt:i4>1</vt:i4></vt:variant></vt:vector></HeadingPairs><TitlesOfParts><vt:vector size=\"1\" baseType=\"lpstr\"><vt:lpstr>{WORD}</vt:lpstr></vt:vector></TitlesOfParts></Properties>");
    let kind = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
    p.add_part("/docProps/app.xml", kind, app.into_bytes())
        .unwrap();
    p.write().unwrap()
}

/// The parts that have the word, also inside files in the file.
fn found(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for p in package(bytes).parts() {
        let here = (p.data.windows(WORD.len())).any(|w| w == WORD.as_bytes());
        if here || (p.data.starts_with(b"PK") && !found(&p.data).is_empty()) {
            out.push(p.name.clone());
        }
    }
    out.sort();
    out
}

/// Every relationship leads to a part, and every content type is that of a part.
fn sound(name: &str, bytes: &[u8]) {
    let p = package(bytes);
    for (n, _) in &p.content_types().unwrap().overrides {
        assert!(p.part(n).is_some(), "{name}: content type of {n}");
    }
    let sources = p.parts().iter().map(|p| p.name.as_str());
    for source in sources.chain(["/"]) {
        for r in p.relationships(source).unwrap() {
            let target = r.target.split('#').next().unwrap();
            let to = bo_opc::resolve_target(source, target);
            let there =
                r.mode == TargetMode::External || target.is_empty() || p.part(&to).is_some();
            assert!(there, "{name}: {source} -> {to}");
        }
    }
}

/// Compare the three files of one case; what is wrong goes to `bad`.
fn check(name: &str, had: &[u8], deleted: &[u8], undone: &[u8], bad: &mut Vec<String>) {
    sound(name, deleted);
    sound(name, undone);
    let left = found(deleted);
    if !left.is_empty() {
        bad.push(format!("{name}: still there: {left:?}"));
    }
    let content = |b: &[u8]| -> Vec<String> {
        let all = found(b).into_iter();
        all.filter(|n| !n.starts_with("/docProps/")).collect()
    };
    let (before, after) = (content(had), content(undone));
    assert!(!before.is_empty(), "{name}: nothing to look for");
    if after.len() != before.len() {
        bad.push(format!("{name}: undo: {before:?} became {after:?}"));
    }
    // To look at with other programs.
    if let Ok(dir) = std::env::var("BO_DELETED_OUT") {
        let (stem, ext) = name.rsplit('/').next().unwrap().rsplit_once('.').unwrap();
        std::fs::write(format!("{dir}/{stem}-deleted.{ext}"), deleted).unwrap();
        std::fs::write(format!("{dir}/{stem}-undone.{ext}"), undone).unwrap();
    }
}

fn ok(r: &str) -> Value {
    let r: Value = serde_json::from_str(r).unwrap();
    assert!(r.get("error").is_none_or(Value::is_null), "{r}");
    r
}

#[test]
fn documents() {
    let mut bad = Vec::new();
    for name in [
        "doc/comments-02-replies.docx",
        "doc/images-02-anchored-wrap.docx",
        "doc/notes-01-footnotes.docx",
        "doc/notes-02-endnotes.docx",
        "doc/r13-22-smartart.docx",
        "doc/r13-23-bieu-do.docx",
        "doc/r14-19-ole-embedded-sheet.docx",
    ] {
        let had = listed(&marked(&corpus(name)));
        let mut e = Engine::with_bundled_fonts();
        e.open(&had, "a.docx").unwrap();
        let mut run = |c: Value| ok(&e.command_json(&c.to_string()).unwrap());
        run(json!({"cmd":"selectAll"}));
        run(json!({"cmd":"deleteBackward"}));
        let deleted = e.save_docx().unwrap();
        ok(&e.command_json(r#"{"cmd":"undo"}"#).unwrap());
        let undone = e.save_docx().unwrap();
        check(name, &had, &deleted, &undone, &mut bad);
    }
    assert_eq!(bad.join("\n"), "");
}

#[test]
fn presentations() {
    let mut bad = Vec::new();
    for name in [
        "slide/slide-edit-charts.pptx",
        "slide/slide-edit-chartex.pptx",
        "slide/slide-edit-smartart-pictures.pptx",
        "slide/slide-edit-media.pptx",
        "slide/slide-images-shapes.pptx",
        "slide/slide-model3d-scenes.pptx",
        "slide/slide-notes-multi.pptx",
        "slide/slide-rec-camera-ink.pptx",
        "slide/slide-zoom-summary.pptx",
    ] {
        let had = listed(&marked(&corpus(name)));
        let mut e = Engine::with_bundled_fonts();
        e.open(&had, "a.pptx").unwrap();
        let slides = |e: &Engine| e.presentation().unwrap().slides.len();
        let n = slides(&e);
        let run = |e: &mut Engine, c: &str| ok(&e.slide_command_json(c).unwrap());
        run(&mut e, &json!({"cmd":"addComment","text":WORD}).to_string());
        let had = e.save_pptx().unwrap();
        run(&mut e, &json!({"cmd":"addSlide","after":n - 1}).to_string());
        for _ in 0..n {
            run(&mut e, r#"{"cmd":"deleteSlide","index":0}"#);
        }
        let deleted = e.save_pptx().unwrap();
        for _ in 0..=n {
            run(&mut e, r#"{"cmd":"undo"}"#);
        }
        assert_eq!(slides(&e), n);
        let undone = e.save_pptx().unwrap();
        check(name, &had, &deleted, &undone, &mut bad);
    }
    assert_eq!(bad.join("\n"), "");
}

#[test]
fn objects_of_a_slide() {
    let mut bad = Vec::new();
    for name in [
        "slide/slide-edit-charts.pptx",
        "slide/slide-edit-smartart-pictures.pptx",
        "slide/slide-images-shapes.pptx",
        "slide/slide-edit-media.pptx",
    ] {
        let had = marked(&corpus(name));
        let mut e = Engine::with_bundled_fonts();
        e.open(&had, "a.pptx").unwrap();
        let run = |e: &mut Engine, c: &str| ok(&e.slide_command_json(c).unwrap());
        let n = e.presentation().unwrap().slides.len();
        let mut steps = 0;
        for i in 0..n {
            run(&mut e, &json!({"cmd":"goTo","slide":i}).to_string());
            run(&mut e, r#"{"cmd":"selectAll"}"#);
            run(&mut e, r#"{"cmd":"delete"}"#);
            // An emptied placeholder goes with the next; there may be nothing left.
            for c in [r#"{"cmd":"selectAll"}"#, r#"{"cmd":"delete"}"#] {
                e.slide_command_json(c).unwrap();
            }
            steps += 2;
        }
        let deleted = e.save_pptx().unwrap();
        for _ in 0..steps {
            e.slide_command_json(r#"{"cmd":"undo"}"#).unwrap();
        }
        let undone = e.save_pptx().unwrap();
        check(name, &had, &deleted, &undone, &mut bad);
    }
    assert_eq!(bad.join("\n"), "");
}

#[test]
fn workbooks() {
    let mut bad = Vec::new();
    for name in [
        "sheet/comments-1.xlsx",
        "sheet/drawing-objects-1.xlsx",
        "sheet/shapegroup-3.xlsx",
        "sheet/smartart-1.xlsx",
        "sheet/sst-1.xlsx",
        "sheet/tables-1.xlsx",
        "sheet/threaded-1.xlsx",
        "sheet/timeline-1.xlsx",
        "sheet/writer-cell-media-1.xlsx",
        "sheet/writer-cf-pivot-1.xlsx",
        "sheet/writer-chartex-box-1.xlsx",
        "sheet/writer-charts-1.xlsx",
    ] {
        let had = listed(&marked(&corpus(name)));
        let mut e = SheetEngine::new();
        e.open(&had, "a.xlsx").unwrap();
        let n = e.info().unwrap().sheets.len();
        e.add_sheet(Some("Empty")).unwrap();
        let names: Vec<String> = e
            .workbook()
            .unwrap()
            .sheets
            .iter()
            .map(|s| s.name.clone())
            .collect();
        for _ in 0..n {
            let at = e
                .workbook()
                .unwrap()
                .sheets
                .iter()
                .position(|s| s.name != "Empty")
                .unwrap();
            e.delete_sheet(at).unwrap();
        }
        let deleted = e.save("xlsx", 0).unwrap();
        while e.undo().unwrap() {}
        let undone = e.save("xlsx", 0).unwrap();
        check(name, &had, &deleted, &undone, &mut bad);
        // Nor the names of the sheets.
        for p in package(&deleted).parts() {
            let text = String::from_utf8_lossy(&p.data);
            for n in names.iter().filter(|n| n.len() > 3 && *n != "Empty") {
                let quoted = [
                    format!("\"{n}\""),
                    format!(">{n}<"),
                    format!("{n}!"),
                    format!("{n}'!"),
                ];
                if quoted.iter().any(|q| text.contains(q)) {
                    bad.push(format!("{name}: {n} is in {}", p.name));
                }
            }
        }
    }
    assert_eq!(bad.join("\n"), "");
}

#[test]
fn pictures_of_a_sheet() {
    for name in ["sheet/drawing-objects-1.xlsx", "sheet/shapegroup-3.xlsx"] {
        let had = package(&corpus(name));
        let media = |p: &Package| {
            let all = p.parts().iter().map(|p| p.name.clone());
            all.filter(|n| n.starts_with("/xl/media/"))
                .collect::<Vec<_>>()
        };
        assert!(!media(&had).is_empty());
        let mut e = SheetEngine::new();
        e.open(&corpus(name), "a.xlsx").unwrap();
        let mut n = 0;
        while e
            .exec_json(r#"{"cmd":"deleteShape","sheet":0,"index":0}"#)
            .is_ok()
        {
            n += 1;
        }
        assert!(n > 0, "{name}");
        let deleted = e.save("xlsx", 0).unwrap();
        sound(name, &deleted);
        assert_eq!(media(&package(&deleted)), Vec::<String>::new(), "{name}");
        while e.undo().unwrap() {}
        let undone = package(&e.save("xlsx", 0).unwrap());
        assert_eq!(media(&undone), media(&had), "{name}");
    }
}

#[test]
fn what_was_unused_when_opened_stays() {
    for (name, dir) in [
        ("doc/images-02-anchored-wrap.docx", "/word"),
        ("slide/slide-images-shapes.pptx", "/ppt"),
        ("sheet/drawing-objects-1.xlsx", "/xl"),
    ] {
        let mut p = package(&corpus(name));
        let parts = [
            format!("{dir}/media/never.png"),
            "/other/data.bin".to_owned(),
        ];
        for n in &parts {
            p.add_part(n, "application/octet-stream", b"kept".to_vec())
                .unwrap();
        }
        let bytes = p.write().unwrap();
        let saved = if dir == "/xl" {
            let mut e = SheetEngine::new();
            e.open(&bytes, "a.xlsx").unwrap();
            e.exec_json(r#"{"cmd":"deleteShape","sheet":0,"index":0}"#)
                .unwrap();
            e.save("xlsx", 0).unwrap()
        } else if dir == "/ppt" {
            let mut e = Engine::with_bundled_fonts();
            e.open(&bytes, "a.pptx").unwrap();
            ok(&e.slide_command_json(r#"{"cmd":"addSlide"}"#).unwrap());
            ok(&e
                .slide_command_json(r#"{"cmd":"deleteSlide","index":0}"#)
                .unwrap());
            e.save_pptx().unwrap()
        } else {
            let mut e = Engine::with_bundled_fonts();
            e.open(&bytes, "a.docx").unwrap();
            ok(&e.command_json(r#"{"cmd":"selectAll"}"#).unwrap());
            ok(&e.command_json(r#"{"cmd":"deleteBackward"}"#).unwrap());
            e.save_docx().unwrap()
        };
        sound(name, &saved);
        for n in &parts {
            assert!(package(&saved).part(n).is_some(), "{name}: {n}");
        }
    }
}
