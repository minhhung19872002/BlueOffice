//! Files made to break the readers: lengths at the end of the range and very long formulas.
#![allow(clippy::unwrap_used)]

mod support;

use bo_engine::{Engine, SheetEngine};
use bo_odf::{from_openformula, to_openformula};
use std::time::{Duration, Instant};
use support::{corpus, with_parts};

/// `xml` with every length in it (`…pt`, `…cm`, `…in`) set to `to`.
fn stretched(xml: &str, to: &str) -> String {
    xml.split('"')
        .map(|v| {
            let number = ["pt", "cm", "mm", "in"]
                .iter()
                .find_map(|u| v.strip_suffix(u))
                .is_some_and(|n| n.parse::<f64>().is_ok());
            if number {
                to
            } else {
                v
            }
        })
        .collect::<Vec<_>>()
        .join("\"")
}

/// The largest lengths a twip count in 32 bits holds, and lengths a sum of which may not.
const LENGTHS: [&str; 6] = [
    "107374182pt",
    "-107374182pt",
    "60000000pt",
    "-60000000pt",
    "50000pt",
    "1e300cm",
];

#[test]
fn extreme_lengths_of_text_documents_are_not_added_up() {
    // Overflow panics in the test profile.
    for path in corpus("doc", "docx") {
        let doc = bo_docx::read_docx(&std::fs::read(&path).unwrap()).unwrap();
        let odt = bo_odf::write_odt(&doc).unwrap();
        for to in LENGTHS {
            let bad = with_parts(&odt, |xml| stretched(xml, to));
            let back = bo_odf::read_odt(&bad).unwrap();
            for s in &back.sections {
                let p = &s.page;
                let sum = [p.width, p.margin_left, p.margin_right]
                    .iter()
                    .map(|t| i64::from(t.0).abs())
                    .sum::<i64>();
                assert!(sum < i64::from(i32::MAX), "{to}: {}", path.display());
            }
            bo_docx::write_docx(&back).unwrap();
        }
    }
}

#[test]
fn extreme_lengths_of_sheets_and_slides_are_not_added_up() {
    for path in corpus("sheet", "xlsx") {
        let mut e = SheetEngine::new();
        e.open(&std::fs::read(&path).unwrap(), "a.xlsx").unwrap();
        let ods = bo_odf::write_ods(&bo_engine::sheet::workbook_to_ods(
            e.workbook().unwrap(),
            &bo_sheet::numfmt::Locale::default(),
        ))
        .unwrap();
        for to in LENGTHS {
            let bad = with_parts(&ods, |xml| stretched(xml, to));
            bo_odf::read_ods(&bad).unwrap();
        }
    }
    for path in corpus("slide", "pptx").into_iter().step_by(4) {
        let mut e = Engine::with_bundled_fonts();
        e.open(&std::fs::read(&path).unwrap(), "a.pptx").unwrap();
        let odp = e.export_as("odp").unwrap();
        for to in LENGTHS {
            let bad = with_parts(&odp, |xml| stretched(xml, to));
            bo_odf::read_odp_deck(&bad).unwrap();
        }
    }
}

#[test]
fn very_long_formulas_take_time_in_proportion_to_their_length() {
    let pieces = [
        ":", "a:", "A1:", "Sheet1:", "$", "'", "''", "'a'", "[", "[1", "[1]", "]", "[[", "a[", "(",
        "{", "\"", "#", "#REF!", " ", "A1 ", ".", "!", "a!", "A1!", "[.", "[.A1:", "'a'.", "'a'#",
        "~", "|", ";", "\u{e9}:",
    ];
    for p in pieces {
        let long = p.repeat(40_000 / p.chars().count());
        for text in [long.clone(), format!("{long}!A1"), format!("A1:{long}")] {
            let start = Instant::now();
            let of = to_openformula(&text);
            let _ = from_openformula(&of);
            let _ = from_openformula(&format!("of:={text}"));
            let took = start.elapsed();
            assert!(took < Duration::from_secs(2), "{p:?}: {took:?}");
        }
    }
}

#[test]
fn a_reference_over_sheets_is_still_read() {
    for f in [
        "Quý:Năm!A1",
        "SUM(Quý:Năm!A1:B2)",
        "A1:B2",
        "A:C",
        "A1:B2:C3",
    ] {
        let of = to_openformula(f);
        assert_eq!(from_openformula(&of).as_deref(), Some(f), "{of}");
    }
}
