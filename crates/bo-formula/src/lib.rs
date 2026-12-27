//! Spreadsheet formula engine for BlueSheet.
//!
//! Clean-room implementation based on ECMA-376 Part 1, §18.17 (Formulas):
//!
//! * [`parse`] / [`parse_with`] turn formula text (A1 or R1C1) into an [`Expr`];
//!   [`format()`] / [`format_with`] turn it back into text (round-trip stable).
//! * [`adjust_for_change`] and [`offset_relative`] rewrite references for
//!   inserted/deleted rows and columns and for copy/paste.
//! * [`evaluate`] evaluates an expression against any [`CellProvider`].
//! * [`Workbook`] is an in-memory provider with a dependency graph, incremental
//!   recalculation, circular-reference detection (optionally iterative),
//!   volatile functions and dynamic-array spilling.
//! * [`date`] implements serial dates for the 1900 (with the fictitious
//!   1900-02-29) and 1904 date systems.
//!
//! ```
//! use bo_formula::{Value, Workbook};
//!
//! let mut wb = Workbook::with_sheets(&["Sheet1"]);
//! wb.set_a1(0, "A1", "2").unwrap();
//! wb.set_a1(0, "A2", "=A1*21").unwrap();
//! wb.recalculate();
//! assert_eq!(wb.value_a1(0, "A2"), Value::Number(42.0));
//! ```
#![forbid(unsafe_code)]

pub mod ast;
mod cellstore;
pub mod criteria;
pub mod date;
mod eval;
mod filled;
mod format;
mod functions;
mod fxhash;
mod input;
mod lexer;
mod lookupindex;
mod numfmt;
mod parser;
pub mod provider;
mod rangeindex;
pub mod reference;
mod relocate;
mod shift;
mod simple;
pub mod stat;
mod storage;
mod trace;
pub mod value;
mod workbook;

/// Version of the results this engine calculates, written into the files BlueSheet saves: a
/// file with the current number opens with its saved results, an older one is calculated
/// again. **Raise it with every change after which some formula gives another result.**
pub const RESULTS_VERSION: u16 = 2;

/// Timer.
pub fn lap(name: &str) {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let mut l = LAST.lock().unwrap();
    if let (Some(t), false) = (*l, name.is_empty()) { eprintln!("      {name} {:.3}", t.elapsed().as_secs_f64()); }
    *l = Some(std::time::Instant::now());
}

pub use ast::{BinaryOp, Expr, StructItem, StructRef, UnaryOp};
pub use date::DateSystem;
pub use eval::{evaluate, evaluate_area, evaluate_areas, EvalConfig, FormatInput, TextFormatter};
pub use filled::FilledFormula;
pub use format::{format, format_reference, format_with};
pub use functions::{calls_volatile, function_names, is_volatile_function, linear_fit};
pub use input::localized_input;
pub use lookupindex::ExactIndex;
pub use numfmt::{format_number, format_text};
pub use parser::{
    parse, parse_with, ParseError, ParseOptions, RefStyle, MAX_FORMULA_CHARS, MAX_NESTING,
    MAX_TREE_DEPTH,
};
pub use provider::{
    CellProvider, CubeCells, CubeMember, CubeSource, PivotAxisField, PivotInfo, PivotValueCell,
    StoredCells, TableInfo, WebError, WebProvider,
};
pub use reference::{same_name, CellAddr, RefKind, Reference, SheetRef};
pub use relocate::{adjust_for_move, adjust_moved_formula, transpose_refs, MovedBlock, Transposed};
pub use shift::{
    adjust_for_band_change, adjust_for_change, adjust_for_row_set, offset_relative, RowSet,
    StructuralChange,
};
pub use storage::{from_storage, storage_prefix, to_storage};
pub use trace::{trace_formula, FormulaTrace, TraceStep};
pub use value::{Area, Array, ErrorKind, ImageValue, Lambda, Value};
pub use workbook::{
    round_decimals, set_stop_check, CellId, IterativeConfig, LoadedValues, ParsedFormula, Workbook,
};
