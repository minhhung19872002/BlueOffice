//! `SheetEngine::lost_as_ods`: what the question before saving an OpenDocument copy names.

#![allow(clippy::unwrap_used)]

use bo_engine::inspect::Feature;
use bo_engine::SheetEngine;

fn lost(name: &str) -> Vec<(Feature, usize)> {
    let path = format!("{}/../../tests/corpus/{name}", env!("CARGO_MANIFEST_DIR"));
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), name).unwrap();
    let before = e.save("xlsx", 0).unwrap();
    let lost = e.lost_as_ods().unwrap();
    // Asking changes nothing.
    assert_eq!(e.save("xlsx", 0).unwrap(), before, "{name}");
    lost.into_iter().map(|f| (f.feature, f.count)).collect()
}

fn features(name: &str) -> Vec<Feature> {
    lost(name).into_iter().map(|f| f.0).collect()
}

#[test]
fn features_an_ods_copy_drops_are_named() {
    for (name, feature) in [
        ("sheet/writer-slicers-1.xlsx", Feature::Slicers),
        ("sheet/writer-timelines-1.xlsx", Feature::Timelines),
        ("sheet/writer-form-controls-1.xlsx", Feature::FormControls),
        ("sheet/query-1.xlsx", Feature::Queries),
        (
            "sheet/writer-chartex-waterfall-1.xlsx",
            Feature::ModernCharts,
        ),
        ("sheet/smartart-1.xlsx", Feature::SmartArt),
        ("macro/macro-vba.xlsm", Feature::Macros),
    ] {
        let found = features(name);
        assert!(found.contains(&feature), "{name}: {found:?}");
    }
}

#[test]
fn features_an_ods_copy_keeps_are_not_named() {
    for name in [
        "values-1",
        "styles-1",
        "links-1",
        "names-1",
        "validation-1",
        "comments-1",
        "charts-1",
        "sparklines-1",
        "threaded-1",
    ] {
        let found = lost(&format!("sheet/{name}.xlsx"));
        assert!(found.is_empty(), "{name}: {found:?}");
    }
}

/// `--ignored --nocapture`: what every file of the corpus loses.
#[test]
#[ignore = "a listing"]
fn list_the_corpus() {
    let dir = format!("{}/../../tests/corpus/sheet", env!("CARGO_MANIFEST_DIR"));
    for f in std::fs::read_dir(dir).unwrap() {
        let name = f.unwrap().file_name().to_string_lossy().into_owned();
        if name.ends_with(".xlsx") {
            let found = lost(&format!("sheet/{name}"));
            if !found.is_empty() {
                println!("LOST {name}: {found:?}");
            }
        }
    }
}
