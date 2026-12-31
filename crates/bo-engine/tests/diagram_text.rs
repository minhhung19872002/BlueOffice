//! Diagrams of a document are drawn as shapes and text, not as a picture: on the page, in the PDF
//! and in print (ECMA-376 Part 1, §21.4; [MS-ODRAWXML] §2.3.2 drawing part).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_pdf::probe::Probe;
use bo_pdf::{ExportChoices, PdfA};
use bo_render::Command;

fn open(name: &str) -> Engine {
    let path = format!(
        "{}/../../tests/corpus/doc/{name}.docx",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "a.docx").unwrap();
    e
}

fn squeezed(parts: &[String]) -> String {
    let text = parts.concat();
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The words of each diagram, in reading order.
const DIAGRAMS: &[(&str, &[&str])] = &[
    (
        "smartart-06-assistant-rtl",
        &["Giámđốc", "Thưký", "Kỹthuật", "Trợlýkỹthuật", "Pháttriển"],
    ),
    (
        "office-30-so-do-du-phong",
        &["Tiếpnhận", "Thẩmđịnh", "Phêduyệt", "Trảkếtquả"],
    ),
];

/// The words of a diagram read back from the PDF once each and in order, in every kind of PDF, and
/// no picture is left of it.
#[test]
fn words_of_a_diagram_read_back_from_the_pdf() {
    let kinds = [
        ExportChoices::default(),
        ExportChoices {
            tagged: true,
            ..ExportChoices::default()
        },
        ExportChoices {
            pdfa: Some(PdfA::A2b),
            bookmarks: true,
            ..ExportChoices::default()
        },
    ];
    for (name, words) in DIAGRAMS {
        let e = open(name);
        let diagram =
            |c: &Command| matches!(c, Command::Image { image, .. } if image.contains("/diagrams/"));
        assert!(!e.page(0).unwrap().commands.iter().any(diagram), "{name}");
        for kind in &kinds {
            let pdf = e.export_pdf_with(kind).unwrap();
            let pages = Probe::parse(&pdf).unwrap().page_texts(true);
            let text = squeezed(&pages[0]);
            let mut from = 0;
            for word in *words {
                let at = text[from..].find(word);
                assert!(
                    at.is_some(),
                    "{name} {kind:?}: {word} after {from} in {text}"
                );
                from += at.unwrap() + word.len();
            }
            let once = words.last().unwrap();
            assert_eq!(text.matches(once).count(), 1, "{name} {kind:?}: {once}");
        }
    }
}

/// The page on the screen and each PDF show the same: a tagged PDF draws charts and diagrams as
/// the page does.
#[test]
fn every_pdf_has_the_words_of_the_page() {
    for name in [
        "smartart-06-assistant-rtl",
        "smartart-03-grid",
        "doc-chart-1",
    ] {
        let e = open(name);
        let mut shown = String::new();
        for c in &e.page(0).unwrap().commands {
            if let Command::Glyphs { text, .. } = c {
                shown.extend(text.chars().filter(|c| !c.is_whitespace()));
            }
        }
        for tagged in [false, true] {
            let choices = ExportChoices {
                tagged,
                ..ExportChoices::default()
            };
            let pdf = e.export_pdf_with(&choices).unwrap();
            let pages = Probe::parse(&pdf).unwrap().page_texts(true);
            let count = squeezed(&pages[0]).chars().count();
            assert_eq!(count, shown.chars().count(), "{name}, tagged {tagged}");
        }
    }
}
