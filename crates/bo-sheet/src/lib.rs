//! BlueSheet core on top of the workbook model ([`bo_model::sheet`]).
//!
//! * [`numfmt`] — number format codes (ECMA-376 Part 1, §18.8.30–31): parse and render.
//! * [`color`] — `CT_Color` resolution (rgb / theme + tint / indexed).
//! * [`formula`] — the [`calc`] boundary implemented with `bo-formula` (recalculation,
//!   reference adjustment for insert/delete, AutoFill and sort).
//! * [`flashfill`] — Flash Fill: learn a text pattern from examples and fill a column.
//! * [`geometry`] — column widths / row heights, offsets, hidden, merges, hit-testing.
#![forbid(unsafe_code)]

pub mod across;
pub mod advfilter;
pub mod analysis;
pub mod band;
pub mod block_move;
pub mod calc;
pub mod calcopts;
pub mod camera;
pub mod cell_format;
pub mod cell_image;
pub mod cell_layout;
pub mod cells;
pub mod cf;
pub mod cf_draw;
mod cf_formulas;
pub mod cf_manage;
pub mod chart;
pub mod chart_recommend;
pub mod chart_style;
pub mod color;
pub mod datamodel;
pub mod datatools;
pub mod diff;
pub mod errcheck;
pub mod fill;
pub mod filter;
pub mod fit;
pub mod flashfill;
pub mod formctl;
pub mod formula;
pub mod geo;
pub mod geometry;
pub mod go;
pub mod headerfooter;
pub mod icons;
pub mod line_copy;
pub mod live;
pub mod merged;
pub mod numfmt;
pub mod ops;
pub mod outline;
pub mod outline_styles;
pub mod own_view;
pub mod pivot;
#[cfg(test)]
mod print_tests;
pub mod render;
pub mod rich;
#[cfg(test)]
mod rich_tests;
pub mod rowcol;
pub mod rule_copy;
pub mod scenario;
pub mod shapes;
pub mod sheets;
pub mod shift;
pub mod slicer;
pub mod solver;
pub(crate) mod solver_ga;
pub(crate) mod solver_nl;
pub mod solver_report;
pub mod sort;
pub mod sparkline;
pub mod spill_cells;
pub mod style;
pub mod style_area;
pub mod style_import;
pub mod table;
pub mod table_copy;
pub mod table_reload;
pub mod table_style;
pub mod timeline;
pub mod typed_width;
pub mod validation;
pub mod viewport;
pub mod whatif;

/// Drop `value` (a large structure of many small allocations: the previous
/// records of a pivot cache, a replaced formula engine) on a background thread on
/// native targets, so the edit does not wait for the deallocation; in place on
/// WebAssembly (single-threaded).
pub(crate) fn drop_in_background<T: Send + 'static>(value: T) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // A failed spawn drops the value with the closure, here.
        let _ = std::thread::Builder::new()
            .name("bo-sheet-drop".into())
            .spawn(move || drop(value));
    }
    #[cfg(target_arch = "wasm32")]
    drop(value);
}
