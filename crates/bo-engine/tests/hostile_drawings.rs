//! Pasting hostile drawings (`bo_hostile::drawings`, the package office programs share on the
//! clipboard): each limit holds, nothing outside is named afterwards, and what is pasted can be
//! saved and opened again.

#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::SlideCommand;
use bo_engine::Engine;
use bo_hostile::{App, Config};
use bo_opc::{Limits, Package};
use std::time::{Duration, Instant};

/// Says which sample is next, past the capture of the test runner: when the program is ended for
/// memory or a deep stack, nothing else tells.
fn next(name: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "sample {name}");
}

fn shapes(e: &Engine) -> usize {
    e.presentation()
        .map_or(0, |p| p.slides[0].data.shapes.len())
}

/// No part of `pkg` names or holds what the samples point to.
fn nothing_outside(name: &str, pkg: &Package) {
    for p in pkg.parts() {
        let text = String::from_utf8_lossy(&p.data);
        for bad in [
            "SENTINEL",
            "bo-drawing-",
            "127.0.0.1",
            "calc.exe",
            "ppaction",
            "etc/passwd",
            "MZ not",
        ] {
            assert!(!text.contains(bad), "{name}: {bad} in {}", p.name);
        }
    }
}

/// The hostile drawings pasted into a document of BlueDoc.
#[test]
fn hostile_drawings_do_no_harm_to_a_document() {
    use base64::Engine as _;
    use serde_json::{json, Value};
    let secret = std::env::temp_dir().join(format!("bo-drawing-doc-{}.txt", std::process::id()));
    std::fs::write(&secret, "SENTINEL-OF-A-FILE").unwrap();
    let url = format!("file:///{}", secret.to_string_lossy().replace('\\', "/"));
    let cfg = Config {
        file_url: url.replace("file:////", "file:///"),
        ..Config::default()
    };
    let good = [
        "plain",
        "linked-too",
        "programs",
        "chart-of-a-file",
        "chart-of-a-program",
    ];
    for d in bo_hostile::drawings(&cfg).unwrap() {
        next(d.name);
        let start = Instant::now();
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        let mut run = |c: Value| -> Value {
            serde_json::from_str(&e.command_json(&c.to_string()).unwrap()).unwrap()
        };
        let drawing = base64::engine::general_purpose::STANDARD.encode(&d.bytes);
        let r = run(json!({"cmd": "clipForms", "drawing": drawing}));
        assert!(r.get("error").is_none(), "{}: {r}", d.name);
        let internal = r["clip"]["internal"].as_str().unwrap().to_owned();
        assert!(internal.is_empty() || d.shapes > 0, "{}", d.name);
        if good.contains(&d.name) {
            assert!(!internal.is_empty(), "{}", d.name);
        }
        if !internal.is_empty() {
            let r = run(json!({"cmd": "paste", "internal": internal}));
            assert!(r.get("error").is_none(), "{}: {r}", d.name);
            // And on to the next program.
            let r = run(json!({"cmd": "clipForms", "internal": internal}));
            if let Some(out) = r["clip"]["drawing"].as_str() {
                let out = base64::engine::general_purpose::STANDARD.decode(out);
                let pkg = Package::read(&out.unwrap(), &Limits::default()).unwrap();
                nothing_outside(d.name, &pkg);
            }
            let saved = e.save_docx().unwrap();
            let pkg = Package::read(&saved, &Limits::default()).unwrap();
            nothing_outside(d.name, &pkg);
            Engine::with_bundled_fonts().open(&saved, "b.docx").unwrap();
        }
        let took = start.elapsed();
        assert!(took < Duration::from_secs(60), "{}: {took:?}", d.name);
    }
    let _ = std::fs::remove_file(secret);
}

#[test]
fn hostile_drawings_do_no_harm() {
    let secret = std::env::temp_dir().join(format!("bo-drawing-{}.txt", std::process::id()));
    std::fs::write(&secret, "SENTINEL-OF-A-FILE").unwrap();
    let url = format!("file:///{}", secret.to_string_lossy().replace('\\', "/"));
    let cfg = Config {
        file_url: url.replace("file:////", "file:///"),
        ..Config::default()
    };
    let deck = std::fs::read(format!(
        "{}/../../tests/corpus/slide/slide-text-bullets.pptx",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    // These must come in, without what is wrong with them.
    let good = [
        "plain",
        "linked-too",
        "programs",
        "chart-of-a-file",
        "chart-of-a-program",
    ];
    for d in bo_hostile::drawings(&cfg).unwrap() {
        next(d.name);
        let start = Instant::now();
        let mut e = Engine::with_bundled_fonts();
        e.open(&deck, "a.pptx").unwrap();
        let before = shapes(&e);
        let taken = e.take_slide_drawing(&d.bytes);
        assert!(!taken || d.shapes > 0, "{}: {}", d.name, d.threat);
        if good.contains(&d.name) {
            assert!(taken, "{}", d.name);
        }
        if taken {
            let r = e
                .slide_command(SlideCommand::Paste { keep_source: false })
                .unwrap();
            assert_eq!(r.error, None, "{}", d.name);
            let new = shapes(&e) - before;
            assert!(new <= d.shapes, "{}: {new}", d.name);
            if good.contains(&d.name) {
                assert_eq!(new, d.shapes, "{}", d.name);
            }
            let saved = e.save_pptx().unwrap();
            let pkg = Package::read(&saved, &Limits::default()).unwrap();
            nothing_outside(d.name, &pkg);
            Engine::new().open(&saved, "b.pptx").unwrap();
        }
        let took = start.elapsed();
        assert!(took < Duration::from_secs(60), "{}: {took:?}", d.name);
    }
    let _ = std::fs::remove_file(secret);
}

/// Every hostile deck as the slides another program copied: refused, or pasted without what it
/// names outside, programs and macros.
#[test]
fn hostile_slides_do_no_harm() {
    let deck = std::fs::read(format!(
        "{}/../../tests/corpus/slide/slide-text-bullets.pptx",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let mut pasted = 0;
    for c in bo_hostile::cases(&Config::default()).unwrap() {
        if c.app != App::Slide {
            continue;
        }
        next(&c.name);
        let start = Instant::now();
        let mut e = Engine::with_bundled_fonts();
        e.open(&deck, "a.pptx").unwrap();
        if e.take_slide_package(&c.bytes) {
            let r = e
                .slide_command(SlideCommand::Paste { keep_source: true })
                .unwrap();
            if r.error.is_none() {
                pasted += 1;
                let saved = e.save_pptx().unwrap();
                let pkg = Package::read(&saved, &Limits::default()).unwrap();
                for p in pkg.parts().iter().filter(|p| p.name.ends_with(".rels")) {
                    let text = String::from_utf8_lossy(&p.data);
                    for bad in ["file:", "\\\\127", "passwd", "vbaProject", "ppaction"] {
                        assert!(!text.contains(bad), "{}: {bad} in {}", c.name, p.name);
                    }
                }
                Engine::new().open(&saved, "b.pptx").unwrap();
            }
        }
        let took = start.elapsed();
        assert!(took < Duration::from_secs(60), "{}: {took:?}", c.name);
    }
    assert!(pasted > 0);
}
