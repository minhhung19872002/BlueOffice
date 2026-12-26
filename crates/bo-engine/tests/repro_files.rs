//! Files that once hung or stopped the engine (docs/cloud/2026-12-26-repro).

use bo_engine::sheet::ViewRequest;
use bo_engine::{Engine, SheetEngine};

fn repro(name: &str) -> Vec<u8> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/cloud/2026-12-26-repro/"
    );
    std::fs::read(format!("{dir}{name}")).expect(name)
}

/// A row that does not fit below the repeated header rows: the layout ends (Word: 3 pages, here 2).
#[test]
fn a_row_too_tall_for_the_repeated_header_ends() {
    let mut e = Engine::with_bundled_fonts();
    let info = e.open(&repro("layout-repeated-header-hang.docx"), "a.docx");
    assert!(info.expect("opens").page_count >= 2);
}

/// A treemap with labels and no values is drawn (as an empty chart).
#[test]
fn a_treemap_without_values_is_drawn() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&repro("chart-treemap-panic.xlsx"), "a.xlsx")
        .expect("opens");
    let view = ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 1200.0,
        height: 900.0,
    };
    e.render_json(&view).expect("draws");
}
