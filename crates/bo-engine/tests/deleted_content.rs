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

/// A recovery copy, written on another thread.
fn aside(later: bo_engine::PendingSave) -> Vec<u8> {
    let bytes = std::thread::spawn(move || later.write()).join();
    bytes.unwrap().unwrap()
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
        "doc/unknown-02-alternate-content.docx",
    ] {
        let had = listed(&marked(&corpus(name)));
        let mut e = Engine::with_bundled_fonts();
        e.open(&had, "a.docx").unwrap();
        let mut run = |c: Value| ok(&e.command_json(&c.to_string()).unwrap());
        run(json!({"cmd":"selectAll"}));
        run(json!({"cmd":"deleteBackward"}));
        let deleted = e.save_docx().unwrap();
        assert_eq!(aside(e.save_docx_later().unwrap()), deleted, "{name}");
        ok(&e.command_json(r#"{"cmd":"undo"}"#).unwrap());
        let undone = e.save_docx().unwrap();
        check(name, &had, &deleted, &undone, &mut bad);
    }
    assert_eq!(bad.join("\n"), "");
}

/// A tracked deletion keeps everything in the file until it is accepted.
#[test]
fn tracked_deletions() {
    let mut bad = Vec::new();
    for name in [
        "doc/comments-02-replies.docx",
        "doc/images-02-anchored-wrap.docx",
        "doc/notes-01-footnotes.docx",
        "doc/notes-02-endnotes.docx",
        "doc/r13-22-smartart.docx",
        "doc/r13-23-bieu-do.docx",
        "doc/r14-19-ole-embedded-sheet.docx",
        "doc/unknown-02-alternate-content.docx",
    ] {
        let had = listed(&marked(&corpus(name)));
        let mut e = Engine::with_bundled_fonts();
        e.open(&had, "a.docx").unwrap();
        let mut run = |c: Value| ok(&e.command_json(&c.to_string()).unwrap());
        run(json!({"cmd":"setTrackChanges","on":true}));
        run(json!({"cmd":"selectAll"}));
        run(json!({"cmd":"deleteBackward"}));
        run(json!({"cmd":"setTrackChanges","on":false}));
        let kept = e.save_docx().unwrap();
        sound(name, &kept);
        let content = |b: &[u8]| -> Vec<String> {
            let all = found(b).into_iter();
            all.filter(|n| !n.starts_with("/docProps/")).collect()
        };
        if content(&kept) != content(&had) {
            bad.push(format!(
                "{name}: before accepting: {:?} became {:?}",
                content(&had),
                content(&kept)
            ));
        }
        ok(&e.command_json(r#"{"cmd":"acceptAllRevisions"}"#).unwrap());
        let gone = e.save_docx().unwrap();
        assert_eq!(aside(e.save_docx_later().unwrap()), gone, "{name}");
        sound(name, &gone);
        let left = content(&gone);
        if !left.is_empty() {
            bad.push(format!("{name}: after accepting: {left:?}"));
        }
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
        assert_eq!(aside(e.save_pptx_later().unwrap()), deleted, "{name}");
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
        assert_eq!(aside(e.save_later().unwrap()), deleted, "{name}");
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
        assert_ne!(media(&had), Vec::<String>::new());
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

/// Check for Issues names what the file has unused and removes it with the next save.
#[test]
fn unused_parts_are_listed_and_removed() {
    for name in [
        "doc/images-02-anchored-wrap.docx",
        "slide/slide-images-shapes.pptx",
        "sheet/drawing-objects-1.xlsx",
    ] {
        let mut p = package(&corpus(name));
        let first = |p: &Package| p.parts().iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let had = first(&p);
        p.add_part("/other/data.bin", "application/octet-stream", WORD.into())
            .unwrap();
        // One that a relationship leads to, which nothing names.
        let owner = had.iter().find(|n| {
            [
                "/word/document.xml",
                "/ppt/slides/slide1.xml",
                "/xl/drawings/drawing1.xml",
            ]
            .contains(&n.as_str())
        });
        let owner = owner.unwrap();
        let dir = &owner[..owner[1..].find('/').unwrap() + 1];
        let never = format!("{dir}/media/never.png");
        p.add_part(&never, "image/png", WORD.into()).unwrap();
        let mut rels = p.relationships(owner).unwrap();
        rels.push(Relationship {
            id: "rIdNever".into(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
                .into(),
            target: never.clone(),
            mode: TargetMode::Internal,
        });
        p.set_relationships(owner, &rels);
        let bytes = p.write().unwrap();
        let sheet = std::path::Path::new(name).extension().unwrap() == "xlsx";
        let deck = std::path::Path::new(name).extension().unwrap() == "pptx";
        let mut book = SheetEngine::new();
        let mut e = Engine::with_bundled_fonts();
        if sheet {
            book.open(&bytes, "a.xlsx").unwrap();
        } else {
            e.open(&bytes, name).unwrap();
        }
        let run = |book: &mut SheetEngine, e: &mut Engine, c: &str| -> Value {
            let r = if sheet {
                book.exec_json(c).unwrap()
            } else if deck {
                e.slide_command_json(c).unwrap()
            } else {
                e.command_json(c).unwrap()
            };
            let r: Value = serde_json::from_str(&r).unwrap();
            let report = [&r["inspection"], &r["result"], &r]
                .into_iter()
                .find(|r| r["inspector"].is_array())
                .unwrap_or_else(|| panic!("{name}: {r}"));
            let all = report["inspector"].as_array().unwrap();
            let f = all.iter().find(|f| f["category"] == "unusedParts");
            f.unwrap().clone()
        };
        let save = |book: &mut SheetEngine, e: &mut Engine| {
            if sheet {
                book.save("xlsx", 0).unwrap()
            } else if deck {
                e.save_pptx().unwrap()
            } else {
                e.save_docx().unwrap()
            }
        };
        let f = run(&mut book, &mut e, r#"{"cmd":"inspect"}"#);
        assert_eq!(f["count"], 2, "{name}: {f}");
        assert_eq!(
            f["details"],
            json!(["other/data.bin", never[1..]]),
            "{name}"
        );
        assert_eq!(found(&save(&mut book, &mut e)).len(), 2, "{name}");
        let c = r#"{"cmd":"inspectRemove","categories":["unusedParts"]}"#;
        assert_eq!(run(&mut book, &mut e, c)["pending"], true, "{name}");
        let saved = save(&mut book, &mut e);
        sound(name, &saved);
        assert_eq!(found(&saved), Vec::<String>::new(), "{name}");
        // Everything else is still there.
        let left = first(&package(&saved));
        for n in had.iter().filter(|n| n.contains("/media/") || *n == owner) {
            assert!(left.contains(n), "{name}: {n}");
        }
    }
}

/// None of the samples has a part that would be taken for unused by mistake.
#[test]
fn samples_have_nothing_unused() {
    let mut all = Vec::new();
    for dir in ["doc", "sheet", "slide", "macro"] {
        let root = format!("{}/../../tests/corpus/{dir}", env!("CARGO_MANIFEST_DIR"));
        for f in std::fs::read_dir(root).unwrap() {
            let path = f.unwrap().path();
            let bytes = std::fs::read(&path).unwrap_or_default();
            if let Ok(p) = Package::read(&bytes, &bo_opc::Limits::default()) {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let unused = bo_opc::links::as_read(&p).unused;
                all.extend(unused.into_iter().map(|n| format!("{name}: {n}")));
            }
        }
    }
    // Its workbook does not name the cache.
    all.retain(|n| !n.starts_with("timeline-1.xlsx"));
    assert_eq!(all, Vec::<String>::new());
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

/// Layouts and masters no slide uses, each with a word and a picture of its own.
#[test]
fn layouts_and_masters() {
    let name = "slide/slide-album-reuse.pptx";
    // One slide, so that it uses only one of the two masters.
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus(name), "a.pptx").unwrap();
    while e.presentation().unwrap().slides.len() > 1 {
        ok(&e
            .slide_command_json(r#"{"cmd":"deleteSlide","index":0}"#)
            .unwrap());
    }
    let mut p = package(&e.save_pptx().unwrap());
    let is =
        |n: &str| n.contains("/slideLayouts/slideLayout") || n.contains("/slideMasters/slideM");
    let parts: Vec<(String, String)> = (p.parts().iter())
        .filter(|p| is(&p.name))
        .map(|p| (p.name.clone(), String::from_utf8(p.data.clone()).unwrap()))
        .collect();
    let word = |i: usize| format!("Zqx{i}deleted");
    for (i, (part, xml)) in parts.iter().enumerate() {
        let pic = format!("<p:pic><p:nvPicPr><p:cNvPr id=\"{}\" name=\"{}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdPic\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"9525\" cy=\"9525\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree>", 900 + i, word(i));
        p.put_part(part, xml.replace("</p:spTree>", &pic).into_bytes());
        let mut rels = p.relationships(part).unwrap();
        rels.push(Relationship {
            id: "rIdPic".into(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
                .into(),
            target: format!("../media/own{i}.png"),
            mode: TargetMode::Internal,
        });
        p.set_relationships(part, &rels);
        let image = [b"\x89PNG\r\n\x1a\n".to_vec(), word(i).into_bytes()].concat();
        p.add_part(&format!("/ppt/media/own{i}.png"), "image/png", image)
            .unwrap();
    }
    let had = p.write().unwrap();
    // Each word is in the layout or master and in its picture.
    let kept = |b: &[u8]| -> Vec<usize> {
        let p = package(b);
        let times = |i: usize| {
            let w = word(i).into_bytes();
            let has = |d: &[u8]| d.windows(w.len()).any(|x| x == w);
            p.parts().iter().filter(|p| has(&p.data)).count()
        };
        (0..parts.len()).map(times).collect()
    };
    assert_eq!(kept(&had), vec![2; parts.len()]);
    let mut e = Engine::with_bundled_fonts();
    e.open(&had, "a.pptx").unwrap();
    let count = |e: &Engine| {
        let p = e.presentation().unwrap();
        (p.masters.len(), p.layouts.len())
    };
    let before = count(&e);
    ok(&e
        .slide_command_json(r#"{"cmd":"masterView","on":true}"#)
        .unwrap());
    // From the last item to the first; one that slides use is refused.
    let mut refused = Vec::new();
    for i in (0..parts.len()).rev() {
        let r = e
            .slide_command_json(&json!({"cmd":"goTo","slide":i}).to_string())
            .unwrap();
        if serde_json::from_str::<Value>(&r).unwrap()["error"].is_string() {
            refused.push(format!("{i}: {r}"));
            continue;
        }
        let r = e
            .slide_command_json(r#"{"cmd":"deleteMasterItem"}"#)
            .unwrap();
        let error = serde_json::from_str::<Value>(&r).unwrap()["error"].clone();
        refused.push(format!("{i} deleted: {error}"));
    }
    ok(&e
        .slide_command_json(r#"{"cmd":"masterView","on":false}"#)
        .unwrap());
    let after = count(&e);
    assert!(
        after.0 < before.0 && after.1 < before.1,
        "{after:?} {refused:?}"
    );
    let deleted = e.save_pptx().unwrap();
    sound(name, &deleted);
    let left = kept(&deleted);
    assert!(left.iter().all(|n| *n == 0 || *n == 2), "{left:?}");
    assert_eq!(
        left.iter().filter(|n| **n == 2).count(),
        after.0 + after.1,
        "{left:?}"
    );
    for _ in 0..parts.len() {
        if count(&e) != before {
            ok(&e.slide_command_json(r#"{"cmd":"undo"}"#).unwrap());
        }
    }
    assert_eq!(count(&e), before);
    let undone = e.save_pptx().unwrap();
    sound(name, &undone);
    assert_eq!(kept(&undone), kept(&had));
    if let Ok(dir) = std::env::var("BO_DELETED_OUT") {
        std::fs::write(format!("{dir}/masters-deleted.pptx"), deleted).unwrap();
        std::fs::write(format!("{dir}/masters-undone.pptx"), undone).unwrap();
    }
}

fn text(bytes: &[u8], part: &str) -> String {
    let p = package(bytes);
    let p = p.part(part);
    p.map_or_else(String::new, |p| String::from_utf8(p.data.clone()).unwrap())
}

fn links(bytes: &[u8]) -> Vec<String> {
    let p = package(bytes);
    let all = p.parts().iter().map(|p| p.name.clone());
    all.filter(|n| n.starts_with("/xl/externalLinks/external"))
        .collect()
}

/// Links to other workbooks go with the last formula or name that uses them; the others are
/// numbered anew. Measured in Excel with the same file.
#[test]
fn links_to_other_workbooks() {
    let bytes = corpus("sheet/external-links.xlsx");
    let open = |b: &[u8]| {
        let mut e = SheetEngine::new();
        e.open(b, "a.xlsx").unwrap();
        e
    };
    assert_eq!(links(&open(&bytes).save("xlsx", 0).unwrap()).len(), 2);

    // The sheet goes, the name still uses the first link.
    let mut e = open(&bytes);
    e.add_sheet(Some("Empty")).unwrap();
    e.delete_sheet(0).unwrap();
    let saved = e.save("xlsx", 0).unwrap();
    sound("name left", &saved);
    assert_eq!(links(&saved).len(), 1);
    assert!(text(&saved, "/xl/workbook.xml").contains("[1]Bảng giá"));
    // Of the other file it keeps the value the name reads (B2), not the one only the sheet read.
    let kept = |b: &[u8]| {
        let e = open(b);
        let link = &e.workbook().unwrap().external_links[0];
        link.cells[0].iter().map(|c| (c.0, c.1)).collect::<Vec<_>>()
    };
    assert_eq!(kept(&bytes), [(1, 1), (2, 1)]);
    assert_eq!(kept(&saved), [(1, 1)]);
    while e.undo().unwrap() {}
    let undone = e.save("xlsx", 0).unwrap();
    sound("undone", &undone);
    assert_eq!(links(&undone).len(), 2);
    assert_eq!(kept(&undone), kept(&bytes));

    // Without the name nothing uses a link: no path and no value of the other files is left.
    let mut p = package(&bytes);
    let wb = text(&bytes, "/xl/workbook.xml");
    let (a, b) = (
        wb.find("<definedNames>").unwrap(),
        wb.find("</definedNames>").unwrap() + "</definedNames>".len(),
    );
    p.put_part(
        "/xl/workbook.xml",
        format!("{}{}", &wb[..a], &wb[b..]).into(),
    );
    let unnamed = p.write().unwrap();
    let mut e = open(&unnamed);
    e.add_sheet(Some("Empty")).unwrap();
    e.delete_sheet(0).unwrap();
    let saved = e.save("xlsx", 0).unwrap();
    sound("none left", &saved);
    assert_eq!(links(&saved), Vec::<String>::new());
    assert!(!text(&saved, "/xl/workbook.xml").contains("externalReference"));

    // The formulas of the first link go: the second is the first now.
    let sheet = text(&unnamed, "/xl/worksheets/sheet1.xml");
    let mut e = open(&unnamed);
    let cells: Vec<(u32, u32)> = (e.workbook().unwrap().sheets[0].cells.iter())
        .filter(|(_, c)| c.formula.as_ref().is_some_and(|f| f.text.contains("[1]")))
        .map(|(at, _)| *at)
        .collect();
    assert!(sheet.contains("[2]S!A1") && !cells.is_empty());
    for (r, c) in &cells {
        e.set_input(0, *r, *c, "").unwrap();
    }
    let saved = e.save("xlsx", 0).unwrap();
    sound("second left", &saved);
    assert_eq!(links(&saved).len(), 1);
    let sheet = text(&saved, "/xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("[1]S!A1") && !sheet.contains("[2]"),
        "{sheet}"
    );
    // It still reads the same file.
    let again = open(&saved);
    let link = &again.workbook().unwrap().external_links[0];
    assert_eq!(link.sheets, ["S"]);

    // A link nothing used when the file was opened stays, with its number.
    let mut p = package(&unnamed);
    let sheet = text(&unnamed, "/xl/worksheets/sheet1.xml").replace("[2]S!A1", "1");
    p.put_part("/xl/worksheets/sheet1.xml", sheet.into_bytes());
    let mut e = open(&p.write().unwrap());
    e.add_sheet(Some("Empty")).unwrap();
    e.delete_sheet(0).unwrap();
    let saved = e.save("xlsx", 0).unwrap();
    assert_eq!(links(&saved).len(), 1);
}

/// The connection of a query table goes with its sheet; one nothing used at opening stays.
#[test]
fn connections_of_query_tables() {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let kind =
        |k: &str| format!("application/vnd.openxmlformats-officedocument.spreadsheetml.{k}+xml");
    let mut p = package(&corpus("sheet/external-links-source.xlsx"));
    let mut add = |source: &str, k: &str, part: &str, target: &str, xml: String| {
        let mut rels = p.relationships(source).unwrap();
        rels.push(Relationship {
            id: "rIdOwn".into(),
            rel_type: format!("{office}{k}"),
            target: target.into(),
            mode: TargetMode::Internal,
        });
        p.set_relationships(source, &rels);
        p.add_part(part, &kind(k), xml.into_bytes()).unwrap();
    };
    add(
        "/xl/worksheets/sheet1.xml",
        "queryTable",
        "/xl/queryTables/queryTable1.xml",
        "../queryTables/queryTable1.xml",
        format!("<queryTable xmlns=\"{main}\" name=\"Data_1\" connectionId=\"1\"/>"),
    );
    let connection = |id: u8, file: &str| {
        format!("<connection id=\"{id}\" name=\"{file}\" type=\"6\" refreshedVersion=\"8\" background=\"1\" saveData=\"1\"><textPr sourceFile=\"{file}.csv\" comma=\"1\"><textFields><textField/></textFields></textPr></connection>")
    };
    add(
        "/xl/workbook.xml",
        "connections",
        "/xl/connections.xml",
        "connections.xml",
        format!(
            "<connections xmlns=\"{main}\">{}{}</connections>",
            connection(1, WORD),
            connection(2, "free")
        ),
    );
    let mut e = SheetEngine::new();
    e.open(&p.write().unwrap(), "a.xlsx").unwrap();
    let same = e.save("xlsx", 0).unwrap();
    assert_eq!(found(&same), ["/xl/connections.xml"]);
    e.add_sheet(Some("Empty")).unwrap();
    while e.info().unwrap().sheets.len() > 1 {
        e.delete_sheet(0).unwrap();
    }
    let deleted = e.save("xlsx", 0).unwrap();
    sound("connections", &deleted);
    assert_eq!(found(&deleted), Vec::<String>::new());
    assert!(text(&deleted, "/xl/connections.xml").contains("free.csv"));
    while e.undo().unwrap() {}
    let undone = e.save("xlsx", 0).unwrap();
    assert_eq!(found(&undone), ["/xl/connections.xml"]);
}
