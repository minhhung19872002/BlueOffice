//! Pasting hostile drawings (`bo_hostile::drawings`, the package office programs share on the
//! clipboard): each limit holds, nothing outside is named afterwards, and what is pasted can be
//! saved and opened again.

#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::SlideCommand;
use bo_engine::Engine;
use bo_hostile::{App, Config};
use bo_opc::{Limits, Package};
use std::time::{Duration, Instant};

fn shapes(e: &Engine) -> usize {
    e.presentation()
        .map_or(0, |p| p.slides[0].data.shapes.len())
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
                    assert!(!text.contains(bad), "{}: {bad} in {}", d.name, p.name);
                }
            }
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
