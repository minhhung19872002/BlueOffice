//! Generated chart texts follow the language of the interface and stay out of the file. The
//! language belongs to the process: a test program of its own, with one test.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, slides: bool, v: &Value) -> Value {
    let v = v.to_string();
    let r = if slides {
        e.slide_command_json(&v)
    } else {
        e.command_json(&v)
    };
    serde_json::from_str(&r.unwrap()).unwrap()
}

/// The keys of a waterfall on the first page: (Vietnamese, English).
fn keys(e: &Engine) -> (bool, bool) {
    let s = e.page_json(0).unwrap();
    (s.contains("Tăng"), s.contains("Increase"))
}

fn saved(e: &Engine, slides: bool) -> Vec<(String, Vec<u8>)> {
    let bytes = if slides { e.save_pptx() } else { e.save_docx() }.unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let parts = pkg.parts().iter();
    parts.map(|p| (p.name.clone(), p.data.clone())).collect()
}

#[test]
fn chart_texts_are_drawn_in_the_language_of_the_interface() {
    let to = |language: &str| json!({ "cmd": "setUiLanguage", "language": language });
    for slides in [false, true] {
        let mut e = Engine::with_bundled_fonts();
        // The language is taken over before a file is open, too.
        let _ = e.command_json(&to("vi-VN").to_string());
        if slides {
            let deck = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tests/corpus/slide/slide-charts-column.pptx"
            );
            e.open(&std::fs::read(deck).unwrap(), "a.pptx").unwrap();
        } else {
            e.open(b"Report", "new.txt").unwrap();
        }
        let chart = json!({ "cmd": "insertChart", "kind": "waterfall", "legend": "b" });
        let undo = run(&mut e, slides, &chart)["canUndo"].clone();
        assert_eq!(keys(&e), (true, false), "slides: {slides}");
        // Nothing to draw again while the language stays.
        assert_eq!(run(&mut e, slides, &to("vi-VN"))["dirty"], json!([]));
        let before = saved(&e, slides);
        let r = run(&mut e, slides, &to("en-US"));
        assert_eq!(r["dirty"][0], json!(0));
        assert_eq!(r["canUndo"], undo);
        assert_eq!(keys(&e), (false, true), "slides: {slides}");
        // The file is the same whoever saves it, and holds neither text.
        for ((name, old), (_, new)) in before.iter().zip(saved(&e, slides)) {
            assert!(*old == new, "{name}");
            let text = String::from_utf8_lossy(&new);
            assert!(
                !text.contains("Tăng") && !text.contains("Increase"),
                "{name}"
            );
        }
    }
}
