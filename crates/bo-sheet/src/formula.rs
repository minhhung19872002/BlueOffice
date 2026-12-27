//! The [`crate::calc`] boundary implemented with the `bo-formula` engine.
//!
//! [`BoFormula`] is both a [`FormulaAdjuster`] (reference rewriting for
//! insert/delete rows and columns, AutoFill and sort) and a [`FormulaEngine`]
//! (recalculation of a [`bo_model::sheet::Workbook`]):
//!
//! * cells, formulas (normal, shared — followers are expanded from the master,
//!   ECMA-376 Part 1, §18.3.1.40 `f` with `t="shared"` — and array formulas),
//!   defined names (§18.2.5), tables (§18.5.1.2), hidden rows (§18.3.1.73) and
//!   the 1904 date system (§18.2.28 `date1904`) are loaded into a
//!   [`bo_formula::Workbook`];
//! * after calculation every formula cell gets its new cached value; dynamic
//!   array results are written into the spilled cells and the anchor's
//!   array range is updated.

use bo_formula::{
    adjust_for_change, adjust_for_row_set, format, offset_relative, parse, DateSystem, ErrorKind,
    LoadedValues, RowSet, TableInfo, Value,
};
use bo_model::sheet::{Cell, CellError, CellRange, CellValue, FormulaKind, Workbook, Worksheet};

use crate::calc::{Dimension, FormulaAdjuster, FormulaEngine, StructuralChange};

/// Sheet name that matches no real sheet: unqualified references in
/// workbook-scope names have no home sheet and are left alone.
const NO_SHEET: &str = "\u{0}";

/// Formula adjuster and calculation engine backed by `bo-formula`.
#[derive(Debug, Clone, Copy, Default)]
pub struct BoFormula {
    /// Fixed serial for `NOW()`/`TODAY()` (tests, reproducible output);
    /// `None` uses the system clock.
    pub now: Option<f64>,
}

impl BoFormula {
    /// An engine using the system clock.
    pub fn new() -> Self {
        BoFormula::default()
    }
}

fn to_change(c: &StructuralChange) -> bo_formula::StructuralChange {
    use bo_formula::StructuralChange as S;
    let (at, count) = (c.at, c.count);
    match (c.dimension, c.insert) {
        (Dimension::Rows, true) => S::InsertRows { at, count },
        (Dimension::Rows, false) => S::DeleteRows { at, count },
        (Dimension::Cols, true) => S::InsertCols { at, count },
        (Dimension::Cols, false) => S::DeleteCols { at, count },
    }
}

impl FormulaAdjuster for BoFormula {
    fn adjust(
        &self,
        formula: &str,
        host_sheet: Option<&str>,
        change: &StructuralChange,
    ) -> Option<String> {
        let expr = parse(formula).ok()?;
        let adjusted = adjust_for_change(
            &expr,
            to_change(change),
            host_sheet.unwrap_or(NO_SHEET),
            &change.sheet,
        );
        (adjusted != expr).then(|| format(&adjusted))
    }

    fn adjust_band(
        &self,
        formula: &str,
        host_sheet: Option<&str>,
        change: &StructuralChange,
        band: (u32, u32),
    ) -> Option<String> {
        let expr = parse(formula).ok()?;
        let adjusted = bo_formula::adjust_for_band_change(
            &expr,
            to_change(change),
            host_sheet.unwrap_or(NO_SHEET),
            &change.sheet,
            band,
        );
        (adjusted != expr).then(|| format(&adjusted))
    }

    fn adjust_rows(
        &self,
        formula: &str,
        host_sheet: Option<&str>,
        sheet: &str,
        rows: &[u32],
        insert: bool,
    ) -> Option<String> {
        let set = if insert {
            RowSet::insert(rows)
        } else {
            RowSet::delete(rows)
        };
        let expr = parse(formula).ok()?;
        let adjusted = adjust_for_row_set(&expr, set, host_sheet.unwrap_or(NO_SHEET), sheet);
        (adjusted != expr).then(|| format(&adjusted))
    }

    fn translate(&self, formula: &str, d_rows: i64, d_cols: i64) -> Option<String> {
        let expr = parse(formula).ok()?;
        let moved = offset_relative(&expr, d_rows, d_cols);
        (moved != expr).then(|| format(&moved))
    }

    fn copies<'a>(&'a self, formula: &'a str) -> Box<dyn Fn(i64, i64) -> Option<String> + 'a> {
        let filled = parse(formula).ok().map(bo_formula::FilledFormula::new);
        Box::new(move |rows, cols| {
            let filled = filled.as_ref().filter(|f| f.moves(rows, cols))?;
            Some(filled.text(rows, cols))
        })
    }

    fn moved(&self, formula: &str, host_sheet: &str, mv: &crate::calc::CellMove) -> Option<String> {
        let expr = parse(formula).ok()?;
        let out = bo_formula::adjust_for_move(&expr, host_sheet, &moved_block(mv));
        (out != expr).then(|| format(&out))
    }

    fn moved_formula(&self, formula: &str, mv: &crate::calc::CellMove) -> Option<String> {
        let expr = parse(formula).ok()?;
        let out = bo_formula::adjust_moved_formula(&expr, &moved_block(mv));
        (out != expr).then(|| format(&out))
    }
}

fn moved_block(mv: &crate::calc::CellMove) -> bo_formula::MovedBlock {
    bo_formula::MovedBlock {
        from_sheet: mv.from_sheet.clone(),
        to_sheet: mv.to_sheet.clone(),
        first_row: mv.first_row,
        first_col: mv.first_col,
        last_row: mv.last_row,
        last_col: mv.last_col,
        d_row: mv.d_rows,
        d_col: mv.d_cols,
        only_cells: mv.only_cells,
    }
}

/// `formula` as the copy of its cell with rows and columns swapped has it.
#[must_use]
pub fn transposed(formula: &str, t: &bo_formula::Transposed<'_>) -> Option<String> {
    let expr = parse(formula).ok()?;
    let out = bo_formula::transpose_refs(&expr, t);
    (out != expr).then(|| format(&out))
}

pub(crate) fn to_value(v: &CellValue, system: DateSystem) -> Value {
    match v {
        CellValue::Empty => Value::Empty,
        CellValue::Number(n) => Value::Number(*n),
        CellValue::Bool(b) => Value::Bool(*b),
        CellValue::Error(e) => Value::Error(ErrorKind::parse(e.as_str()).unwrap_or(ErrorKind::NA)),
        CellValue::Date(s) => bo_formula::date::parse_datetime_text(s, system)
            .map_or_else(|| Value::Text(s.clone()), Value::Number),
        CellValue::Text(_) | CellValue::RichText(_) => Value::Text(v.as_text().unwrap_or_default()),
    }
}

pub(crate) fn to_cell_value(v: &Value) -> CellValue {
    match v.first() {
        Value::Number(n) => CellValue::Number(*n),
        Value::Text(s) => CellValue::Text(s.clone()),
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Error(e) => CellValue::Error(CellError::parse(e.as_str())),
        Value::Empty => CellValue::Number(0.0),
        _ => CellValue::Error(CellError::Value),
    }
}

/// Formula text of a cell, expanding shared-formula followers from their master.
fn formula_text<'f>(
    masters: &std::collections::HashMap<u32, (u32, u32, bo_formula::Expr)>,
    row: u32,
    col: u32,
    f: &'f bo_model::sheet::Formula,
) -> Option<std::borrow::Cow<'f, str>> {
    if !f.text.is_empty() {
        return Some(std::borrow::Cow::Borrowed(&f.text));
    }
    let FormulaKind::Shared { index, .. } = f.kind else {
        return None;
    };
    let (mr, mc, expr) = masters.get(&index)?;
    let moved = offset_relative(
        expr,
        i64::from(row) - i64::from(*mr),
        i64::from(col) - i64::from(*mc),
    );
    Some(std::borrow::Cow::Owned(format(&moved)))
}

/// Whether formula `text` calls a function whose data lives outside the workbook:
/// the cube functions and `RTD` (ECMA-376 Part 1, §18.17.7). BlueSheet has no OLAP
/// connection or real-time data server, so such a cell keeps the result saved in
/// the file (`<v>`, §18.3.1.96) instead of turning into an error on recalculation.
pub(crate) fn external_data_formula(text: &str) -> bool {
    const NAMES: [&str; 8] = [
        "CUBEKPIMEMBER",
        "CUBEMEMBER",
        "CUBEMEMBERPROPERTY",
        "CUBERANKEDMEMBER",
        "CUBESET",
        "CUBESETCOUNT",
        "CUBEVALUE",
        "RTD",
    ];
    // Cheap rejection first: this runs for every formula of the workbook.
    let upper = |needle: &[u8]| {
        text.as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle))
    };
    if !upper(b"CUBE") && !upper(b"RTD") {
        return false;
    }
    let Ok(expr) = parse(text) else {
        return false;
    };
    let mut found = false;
    expr.walk(&mut |e| {
        if let bo_formula::Expr::Call { name, .. } = e {
            found |= NAMES.contains(&name.as_str());
        }
    });
    found
}

/// Whether formula `text` reads nothing but the cube of the workbook's data model: it calls
/// no function without a source here, and names no other connection.
fn model_cube_formula(text: &str) -> bool {
    let Ok(expr) = parse(text) else {
        return false;
    };
    let mut own = true;
    expr.walk(&mut |e| {
        if let bo_formula::Expr::Call { name, args } = e {
            own &= match name.as_str() {
                "CUBEKPIMEMBER" | "CUBEMEMBERPROPERTY" | "RTD" => false,
                "CUBEMEMBER" | "CUBERANKEDMEMBER" | "CUBESET" | "CUBEVALUE" => match args.first() {
                    Some(bo_formula::Expr::Text(c)) => {
                        c.trim().eq_ignore_ascii_case("ThisWorkbookDataModel")
                    }
                    // Which connection a cell names is not known here.
                    _ => false,
                },
                _ => true,
            };
        }
    });
    own
}

/// Whether `cell` is an external-data formula with a saved result to keep; `cube`: the
/// workbook's data model is there to be read, and the only one.
pub(crate) fn keeps_saved_result(cell: &Cell, text: &str, cube: bool) -> bool {
    !matches!(cell.value, CellValue::Empty)
        && external_data_formula(text)
        && !(cube && model_cube_formula(text))
}

/// Most cells of the range of an array formula (four full columns). A larger one is found in
/// damaged files only; the formula is then an ordinary one, and the cells of the range keep
/// their values.
const MAX_ARRAY_RANGE: u64 = 1 << 22;

pub(crate) fn array_range(f: &bo_model::sheet::Formula) -> Option<CellRange> {
    match &f.kind {
        FormulaKind::Array { range } => CellRange::parse(range)
            .filter(|r| u64::from(r.rows()) * u64::from(r.cols()) <= MAX_ARRAY_RANGE),
        _ => None,
    }
}

/// The range of a legacy array formula (entered over a fixed range, not spilling;
/// ECMA-376 Part 1, §18.17.2.4), `None` for every other formula and one over more cells than
/// are filled.
pub fn legacy_array_range(f: &bo_model::sheet::Formula) -> Option<CellRange> {
    if f.dynamic {
        return None;
    }
    array_range(f)
}

/// `(rows, columns)` a formula entered as an array fills, `None` for every other formula and
/// one that spills. One without a usable range (none, or more cells than are filled) is for
/// its own cell only: the file keeps what it says.
pub(crate) fn legacy_array_size(f: &bo_model::sheet::Formula) -> Option<(u32, u32)> {
    if f.dynamic || !matches!(f.kind, FormulaKind::Array { .. }) {
        return None;
    }
    Some(array_range(f).map_or((1, 1), |r| (r.rows(), r.cols())))
}

/// Sets formula `f` (text `text`) of a cell into the engine: a legacy array formula over
/// its range, any other as an ordinary (possibly spilling) formula.
pub(crate) fn set_engine_formula(
    fw: &mut bo_formula::Workbook,
    sheet: usize,
    row: u32,
    col: u32,
    f: &bo_model::sheet::Formula,
    text: &str,
) -> Result<(), bo_formula::ParseError> {
    match legacy_array_size(f) {
        Some((rows, cols)) => fw.set_array_formula(sheet, row, col, text, rows, cols),
        None => fw.set_formula(sheet, row, col, text),
    }
}

pub(crate) fn load(wb: &Workbook, now: Option<f64>) -> bo_formula::Workbook {
    load_with(wb, now, Saved::No)
}

/// Formulas parsed at a time while loading.
pub(crate) const FORMULA_BLOCK: usize = 1 << 16;

/// Whether the cached value of a formula cell can stand for its result when a
/// file is opened. Array formulas and data tables (whose results live in other
/// cells), `ca` "calculate always" cells (§18.3.1.40) and cells without a saved
/// value are calculated.
fn cached_result(cell: &Cell, system: DateSystem) -> Option<Value> {
    let f = cell.formula.as_ref()?;
    if f.calc_always
        || matches!(
            f.kind,
            FormulaKind::Array { .. } | FormulaKind::DataTable { .. }
        )
        || matches!(cell.value, CellValue::Empty)
    {
        return None;
    }
    Some(to_value(&cell.value, system))
}

/// Whether the results saved in a workbook just read all stand, so that no formula has to be
/// calculated to show it: each formula has a result to trust ([`cached_result`]) and none is
/// volatile, by itself or through a defined name.
pub(crate) fn nothing_to_calculate(wb: &Workbook) -> bool {
    let system = DateSystem::Date1900; // only whether there is a result matters
    crate::calcopts::CalcSettings::read(wb).full_precision
        && !(wb.defined_names.iter()).any(|n| bo_formula::calls_volatile(&n.formula))
        && wb.sheets.iter().all(|ws| {
            ws.cells.values().all(|c| {
                c.formula.as_ref().is_none_or(|f| {
                    cached_result(c, system).is_some() && !bo_formula::calls_volatile(&f.text)
                })
            })
        })
}

type Cells = std::collections::BTreeMap<(u32, u32), Cell>;

/// Threads for work of `parts` parts worth a thread: one for less than one part and in
/// WebAssembly.
fn threads_for(parts: usize) -> usize {
    const MAX_THREADS: usize = 8;
    if cfg!(target_arch = "wasm32") || parts == 0 {
        return 1;
    }
    std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_THREADS)
}

/// Calls `f` with consecutive parts of `cells` — on several threads for a big sheet of a
/// native build — and returns the results in order. Parts meet between blocks of rows of
/// the engine's cell store.
fn in_parts<'a, T: Send>(
    cells: &'a Cells,
    f: impl Fn(std::collections::btree_map::Range<'a, (u32, u32), Cell>) -> T + Sync,
) -> Vec<T> {
    /// Below this many cells threads gain nothing noticeable.
    const MIN: usize = 200_000;
    /// A multiple of the rows of a block of the store.
    const ALIGN: u32 = 1024;
    let threads = threads_for(cells.len() / MIN);
    let rows = cells.last_key_value().map_or(0, |(k, _)| k.0) + 1;
    let step = rows.div_ceil(threads as u32).next_multiple_of(ALIGN);
    if threads < 2 || step >= rows {
        return vec![f(cells.range(..))];
    }
    let f = &f;
    std::thread::scope(|s| {
        let parts: Vec<_> = (0..rows)
            .step_by(step as usize)
            .map(|r| s.spawn(move || f(cells.range((r, 0)..(r + step, 0)))))
            .collect();
        parts
            .into_iter()
            .map(|p| {
                p.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

type CellAt<'a> = ((u32, u32), &'a Cell);

/// `f` of every item, in order; on several threads for many items of a native build.
pub(crate) fn map_in_parts<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    /// Below this many formulas threads gain nothing noticeable.
    const MIN: usize = 2_000;
    let threads = threads_for(items.len() / MIN);
    if threads < 2 {
        return items.iter().map(f).collect();
    }
    let f = &f;
    std::thread::scope(|s| {
        let parts: Vec<_> = items
            .chunks(items.len().div_ceil(threads))
            .map(|part| s.spawn(move || part.iter().map(f).collect::<Vec<R>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|p| {
                p.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

/// How a formula cell goes into the engine.
enum Loading<'a> {
    Formula(Box<bo_formula::ParsedFormula>, Option<Value>),
    /// A legacy array formula with its text.
    Array(&'a bo_model::sheet::Formula, std::borrow::Cow<'a, str>),
    /// Unparsable or external-data formula: its cached value, as a constant.
    Constant(Value),
}

/// The formula cells and the positions of the empty cells without a formula, in order.
fn special_cells(cells: &Cells) -> (Vec<CellAt<'_>>, Vec<(u32, u32)>) {
    let parts = in_parts(cells, |cells| {
        let (mut formulas, mut empty) = (Vec::new(), Vec::new());
        for (&k, cell) in cells {
            if cell.formula.is_some() {
                formulas.push((k, cell));
            } else if matches!(cell.value, CellValue::Empty) {
                empty.push(k);
            }
        }
        (formulas, empty)
    });
    let mut parts = parts.into_iter();
    let (mut formulas, mut empty) = parts.next().unwrap_or_default();
    for (f, e) in parts {
        formulas.extend(f);
        empty.extend(e);
    }
    (formulas, empty)
}

/// Which results of the formula cells stand while loading; the others are marked for calculation.
#[derive(Clone, Copy)]
pub(crate) enum Saved<'a> {
    /// None: every formula is calculated.
    No,
    /// All a file can be trusted for ([`cached_result`]).
    All,
    /// Of those, the ones rows or columns inserted or deleted do not change.
    After(&'a bo_formula::LinesMoved),
}

/// Loads `wb` into a formula engine.
pub(crate) fn load_with(wb: &Workbook, now: Option<f64>, saved: Saved<'_>) -> bo_formula::Workbook {
    let mut fw = start_loading(wb, now);
    for (si, ws) in wb.sheets.iter().enumerate() {
        load_sheet(&mut fw, wb, si, ws, saved);
        finish_sheet(&mut fw, si, ws);
    }
    if !crate::calcopts::CalcSettings::read(wb).full_precision {
        crate::calcopts::apply_display_precision(&mut fw, wb);
    }
    fw
}

fn date_system(wb: &Workbook) -> DateSystem {
    if wb.date1904 {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    }
}

/// The formula engine of `wb` with everything but the content of its sheets.
fn start_loading(wb: &Workbook, now: Option<f64>) -> bo_formula::Workbook {
    let system = date_system(wb);
    let names: Vec<&str> = wb.sheets.iter().map(|s| s.name.as_str()).collect();
    let mut fw = bo_formula::Workbook::with_sheets(&names);
    // Sheets of linked workbooks (§18.14), after the workbook's own: `[n]Sheet` holds the
    // values last read from link `n` (`sheetDataSet`), so `[n]Sheet!A1` evaluates to them.
    for (li, link) in wb.external_links.iter().enumerate() {
        for (si, name) in link.sheets.iter().enumerate() {
            let s = fw.add_sheet(&format!("[{}]{name}", li + 1));
            for (r, c, v) in link.cells.get(si).map_or(&[][..], Vec::as_slice) {
                fw.load_value(s, *r, *c, to_value(v, system));
            }
        }
    }
    let calc = crate::calcopts::CalcSettings::read(wb);
    // Before any formula is loaded (it marks every formula for calculation).
    fw.set_iterative(calc.iterative());
    fw.set_date_system(system);
    fw.set_now(now);
    // TEXT() renders with the full number-format engine (§18.8.31).
    fw.set_text_formatter(Some(crate::numfmt::text_function_format));
    // Names and tables first: defining one rebuilds the dependency graph of
    // the formulas already loaded, which is empty at this point.
    for dn in &wb.defined_names {
        let scope = dn.local_sheet.map(|s| s as usize);
        // Names that do not parse (external links, macros) are skipped.
        let _ = fw.define_name(&dn.name, scope, &dn.formula);
    }
    for (si, ws) in wb.sheets.iter().enumerate() {
        for t in &ws.tables {
            let first_row = t.range.first.row;
            fw.add_table(TableInfo {
                name: t.name.clone(),
                sheet: si,
                first_row,
                last_row: t.range.last.row,
                first_col: t.range.first.col,
                columns: t.columns.iter().map(|c| c.name.clone()).collect(),
                header_row: t.header_row_count.unwrap_or(1) > 0,
                totals_row: t.totals_row_count.unwrap_or(0) > 0,
            });
        }
    }
    if crate::pivot::formula_info::workbook_reads_pivots(wb) {
        fw.set_pivots(crate::pivot::formula_info::formula_pivots(wb));
    }
    if crate::datamodel::cube::workbook_reads_cube(wb) {
        fw.set_cube(crate::datamodel::cube::source(wb));
    }
    fw
}

/// Loads the constants and formulas of sheet `si`.
fn load_sheet(
    fw: &mut bo_formula::Workbook,
    wb: &Workbook,
    si: usize,
    ws: &Worksheet,
    saved: Saved<'_>,
) {
    let system = date_system(wb);
    fw.reserve_cells(si, ws.cells.len());
    // The formula cells and the empty (styled) cells, in order.
    let (formulas, empty) = special_cells(&ws.cells);
    // Cells covered by an array formula hold its previous results, not inputs.
    let mut covered: Vec<CellRange> = Vec::new();
    let mut masters = Masters::new();
    for &(at, cell) in &formulas {
        if let Some(range) = cell.formula.as_ref().and_then(array_range) {
            covered.push(range);
        }
        note_master(&mut masters, at, cell);
    }
    let is_covered = |(row, col): (u32, u32)| {
        let here = bo_model::sheet::CellRef { row, col };
        covered.iter().any(|a| a.contains(here) && a.first != here)
    };
    // Constants first: they are most of a big sheet and are prepared by several threads.
    let constants = in_parts(&ws.cells, |cells| {
        LoadedValues::from_sorted(
            cells
                .filter(|(k, c)| c.formula.is_none() && !is_covered(**k))
                .map(|(k, c)| (*k, to_value(&c.value, system))),
        )
    });
    for part in constants {
        fw.load_values(si, part);
    }
    // An empty cell counts as edited, except in a file whose saved results are trusted:
    // those of the formulas reading it are as good as the others.
    if matches!(saved, Saved::No) {
        for &(r, c) in empty.iter().filter(|k| !is_covered(**k)) {
            fw.load_value(si, r, c, Value::Empty);
        }
    }
    // Parsed in blocks, so that only a part of the formulas is held twice.
    for block in formulas.chunks(FORMULA_BLOCK) {
        load_formulas(fw, wb, si, &masters, block, saved);
    }
}

/// Master formulas of shared formulas (§18.3.1.40 `si`), by index.
type Masters = std::collections::HashMap<u32, (u32, u32, bo_formula::Expr)>;

/// Gives the followers of shared formulas (§18.3.1.40 `f` with `si` only) their own text. An edit
/// changes the text of one cell at a time: with followers left, inserted rows would move the
/// references of the first cell only, and deleting that cell would take the formulas of all.
pub fn unshare(ws: &mut Worksheet) {
    fn shared(cell: &Cell) -> Option<(&bo_model::sheet::Formula, u32)> {
        let f = cell.formula.as_ref()?;
        match f.kind {
            FormulaKind::Shared { index, .. } => Some((f, index)),
            _ => None,
        }
    }
    // The cells of the groups; most workbooks have none.
    let cells = in_parts(&ws.cells, |cells| {
        (cells.filter_map(|(k, c)| shared(c).map(|(_, si)| (*k, si)))).collect::<Vec<_>>()
    })
    .concat();
    let mut masters = Masters::new();
    for (at, _) in &cells {
        if let Some(cell) = ws.cells.get(at) {
            note_master(&mut masters, *at, cell);
        }
    }
    let masters: std::collections::HashMap<_, _> = (masters.into_iter())
        .map(|(si, (r, c, e))| (si, (r, c, bo_formula::FilledFormula::new(e))))
        .collect();
    let texts = map_in_parts(&cells, |((r, c), si)| {
        let (mr, mc, master) = masters.get(si)?;
        Some(master.text(
            i64::from(*r) - i64::from(*mr),
            i64::from(*c) - i64::from(*mc),
        ))
    });
    for ((at, _), text) in cells.iter().zip(texts) {
        let Some(f) = ws.cells.get_mut(at).and_then(|c| c.formula.as_mut()) else {
            continue;
        };
        if f.text.is_empty() {
            let Some(text) = text else { continue };
            f.text = text;
        }
        f.kind = FormulaKind::Normal;
    }
}

fn note_master(masters: &mut Masters, (r, c): (u32, u32), cell: &Cell) {
    let Some(f) = &cell.formula else {
        return;
    };
    let FormulaKind::Shared {
        index,
        range: Some(_),
    } = f.kind
    else {
        return;
    };
    if let (false, Ok(e)) = (f.text.is_empty(), parse(&f.text)) {
        masters.entry(index).or_insert((r, c, e));
    }
}

/// Loads the formula cells `block` of sheet `si`.
fn load_formulas(
    fw: &mut bo_formula::Workbook,
    wb: &Workbook,
    si: usize,
    masters: &Masters,
    block: &[CellAt],
    saved: Saved<'_>,
) {
    let system = date_system(wb);
    let cube = fw.recalculates_cube();
    let loading = {
        let fw = &*fw;
        map_in_parts(block, |&((r, c), cell)| {
            let constant = || Loading::Constant(to_value(&cell.value, system));
            let Some((f, text)) =
                (cell.formula.as_ref()).and_then(|f| Some((f, formula_text(masters, r, c, f)?)))
            else {
                return constant();
            };
            if keeps_saved_result(cell, &text, cube) {
                return constant();
            }
            if legacy_array_size(f).is_some() {
                return Loading::Array(f, text);
            }
            let cached = match saved {
                Saved::No => None,
                Saved::All => cached_result(cell, system),
                Saved::After(moved) => {
                    let known = cached_result(cell, system)
                        .filter(|_| !matches!(cell.value, CellValue::Error(_)));
                    return match (known, fw.parse_moved(si, r, c, &text, moved)) {
                        (known, Ok((p, keeps))) => {
                            Loading::Formula(Box::new(p), known.filter(|_| keeps))
                        }
                        _ => constant(),
                    };
                }
            };
            match fw.parse_formula(si, r, c, &text, cached.is_none()) {
                Ok(p) => Loading::Formula(Box::new(p), cached),
                Err(_) => constant(),
            }
        })
    };
    for (&((r, c), cell), how) in block.iter().zip(loading) {
        let value = match how {
            Loading::Formula(p, cached) => {
                fw.load_parsed(si, r, c, *p, cached);
                continue;
            }
            Loading::Array(f, text) => {
                if set_engine_formula(fw, si, r, c, f, &text).is_ok() {
                    continue;
                }
                to_value(&cell.value, system)
            }
            Loading::Constant(value) => value,
        };
        // In a trusted file the readers of the constant have saved results too.
        if !matches!(saved, Saved::No) {
            fw.load_value(si, r, c, value);
        } else {
            fw.set_value(si, r, c, value);
        }
    }
}

/// What a sheet has besides cells: hidden and filtered rows.
fn finish_sheet(fw: &mut bo_formula::Workbook, si: usize, ws: &Worksheet) {
    // Bulk: `set_row_hidden` would mark every formula once per hidden row (a
    // filtered list of a million rows). Without a trusted cache every formula
    // is already marked by `load_formula`; with one, cached `SUBTOTAL`
    // results already account for the hidden rows.
    for (&r, info) in &ws.rows {
        if info.hidden {
            fw.load_row_hidden(si, r);
        }
    }
    fw.load_filter_spans(si, crate::filter::filter_spans(ws));
}

/// [`load_with`] of a workbook with trusted results in slices, for a thread that has other
/// work in between. Only for a workbook with [`nothing_to_calculate`]; it must not change
/// between two slices.
pub(crate) struct Slices {
    fw: bo_formula::Workbook,
    sheet: usize,
    /// Where the next slice of the sheet starts.
    next: (u32, u32),
    /// The constants of the sheet are loaded.
    formulas: bool,
    masters: Masters,
}

impl Slices {
    pub(crate) fn new(wb: &Workbook, now: Option<f64>) -> Self {
        Slices {
            fw: start_loading(wb, now),
            sheet: 0,
            next: (0, 0),
            formulas: false,
            masters: Masters::new(),
        }
    }

    /// Loads about `cells` more cells; whether there are more.
    pub(crate) fn step(&mut self, wb: &Workbook, cells: usize) -> bool {
        /// Rows of constants loaded together: whole blocks of the engine's cell store.
        const ROWS: u32 = 1024;
        let Some(ws) = wb.sheets.get(self.sheet) else {
            return false;
        };
        let si = self.sheet;
        // Passing over a cell of the other kind is cheap.
        let (mut budget, look) = (cells.max(1), cells.saturating_mul(8).max(8));
        if self.formulas {
            let mut block: Vec<CellAt> = Vec::new();
            let mut last = None;
            for (&at, cell) in ws.cells.range(self.next..).take(look) {
                last = Some(at);
                if cell.formula.is_some() {
                    block.push((at, cell));
                    if block.len() >= budget {
                        break;
                    }
                }
            }
            load_formulas(&mut self.fw, wb, si, &self.masters, &block, Saved::All);
            if let Some((r, c)) = last {
                self.next = (r, c + 1);
                return true;
            }
            finish_sheet(&mut self.fw, si, ws);
            self.sheet += 1;
            self.next = (0, 0);
            self.formulas = false;
            self.masters.clear();
            return self.sheet < wb.sheets.len();
        }
        if self.next == (0, 0) {
            self.fw.reserve_cells(si, ws.cells.len());
        }
        let system = date_system(wb);
        while let Some((&(row, _), _)) = ws.cells.range(self.next..).next() {
            let end = (row / ROWS + 1) * ROWS;
            let (mut seen, masters) = (0, &mut self.masters);
            let values = LoadedValues::from_sorted(ws.cells.range(self.next..(end, 0)).filter_map(
                |(&at, c)| {
                    seen += 1;
                    if c.formula.is_some() {
                        note_master(masters, at, c);
                        return None;
                    }
                    Some((at, to_value(&c.value, system)))
                },
            ));
            self.fw.load_values(si, values);
            self.next = (end, 0);
            budget = budget.saturating_sub(seen);
            if budget == 0 {
                return true;
            }
        }
        self.next = (0, 0);
        self.formulas = true;
        true
    }

    /// The engine, after [`Slices::step`] had no more.
    pub(crate) fn finish(self) -> bo_formula::Workbook {
        self.fw
    }
}

impl FormulaEngine for BoFormula {
    fn recalculate(&mut self, wb: &mut Workbook) {
        let mut fw = load(wb, self.now);
        fw.recalculate();
        for si in 0..wb.sheets.len() {
            let anchors: Vec<(u32, u32)> = wb.sheets[si]
                .cells
                .iter()
                .filter(|(_, c)| c.formula.is_some())
                .map(|(&k, _)| k)
                .collect();
            write_back(&fw, wb, si, &anchors);
        }
        crate::whatif::calculate_data_tables(&mut fw, wb);
    }
}

/// The part of [`write_back`] for the common case: a normal formula with a single,
/// non-picture result, set with one look-up of the cell — or, when the anchors are
/// sorted and cover a good part of the sheet, in one ordered walk over its cells (a
/// recalculation of 100 000 formulas wrote them back with three look-ups each). Returns
/// the anchors left for the general code.
fn write_plain_results(
    fw: &bo_formula::Workbook,
    ws: &mut bo_model::sheet::Worksheet,
    si: usize,
    anchors: &[(u32, u32)],
) -> Vec<(u32, u32)> {
    let mut rest = Vec::new();
    let set = |k: (u32, u32), cell: &mut Cell, rest: &mut Vec<(u32, u32)>| {
        let Some(f) = &cell.formula else {
            return;
        };
        if f.kind != FormulaKind::Normal || cell.image.is_some() {
            rest.push(k);
            return;
        }
        let value = fw.value(si, k.0, k.1);
        if matches!(value, Value::Image(_)) || fw.spill_range(si, k.0, k.1).is_some() {
            rest.push(k);
            return;
        }
        cell.value = to_cell_value(&value);
    };
    let (Some(&first), Some(&last)) = (anchors.first(), anchors.last()) else {
        return rest;
    };
    let sorted = anchors.windows(2).all(|w| w[0] < w[1]);
    if sorted && anchors.len() >= 64 && anchors.len() * 4 >= ws.cells.len() {
        let mut next = anchors.iter().copied().peekable();
        for (&k, cell) in ws.cells.range_mut(first..=last) {
            while next.next_if(|a| *a < k).is_some() {}
            if next.next_if_eq(&k).is_some() {
                set(k, cell, &mut rest);
            }
        }
    } else {
        for &k in anchors {
            if let Some(cell) = ws.cells.get_mut(&k) {
                set(k, cell, &mut rest);
            }
        }
    }
    rest
}

/// Copies calculated values of formula cells `anchors` of sheet `si` from the
/// engine into the model (spilled results included).
pub(crate) fn write_back(
    fw: &bo_formula::Workbook,
    wb: &mut Workbook,
    si: usize,
    anchors: &[(u32, u32)],
) {
    let Some(ws) = wb.sheets.get_mut(si) else {
        return;
    };
    // Plain results (no array, spill or picture) are set in place first; the rest below.
    let rest = write_plain_results(fw, ws, si, anchors);
    for &(r, c) in &rest {
        if ws
            .cells
            .get(&(r, c))
            .is_none_or(|cell| cell.formula.is_none())
        {
            continue;
        }
        let value = fw.value(si, r, c);
        let spill = fw.spill_range(si, r, c);
        let old = ws
            .cells
            .get(&(r, c))
            .and_then(|cell| cell.formula.as_ref())
            .and_then(array_range);
        // Clear results of the previous array that are no longer covered.
        if let Some(old) = old {
            let clear = |(rr, cc): (u32, u32), cell: &mut Cell| {
                let inside = spill.is_some_and(|a| a.contains(si, rr, cc));
                if (rr, cc) != (r, c) && !inside && cell.formula.is_none() {
                    cell.value = CellValue::Empty;
                }
            };
            let (first, last) = (old.first, old.last);
            if old.rows() as usize * old.cols() as usize > ws.cells.len() {
                let area = (first.row, first.col)..=(last.row, last.col);
                for (&at, cell) in ws.cells.range_mut(area) {
                    if (first.col..=last.col).contains(&at.1) {
                        clear(at, cell);
                    }
                }
            } else {
                for rr in first.row..=last.row {
                    for cc in first.col..=last.col {
                        if let Some(cell) = ws.cells.get_mut(&(rr, cc)) {
                            clear((rr, cc), cell);
                        }
                    }
                }
            }
        }
        if let Some(cell) = ws.cells.get_mut(&(r, c)) {
            cell.value = to_cell_value(&value);
            // `IMAGE` results ([MS-XLSX] §2.3.6.1.11): the cell shows the picture.
            cell.image = crate::cell_image::formula_image(&value);
            if let (Some(a), Some(f)) = (spill, cell.formula.as_mut()) {
                // A legacy array formula keeps the range it was entered in.
                if !f.text.is_empty() && legacy_array_size(f).is_none() {
                    f.dynamic = true;
                    let range = CellRange::new(
                        bo_model::sheet::CellRef {
                            row: a.r1,
                            col: a.c1,
                        },
                        bo_model::sheet::CellRef {
                            row: a.r2,
                            col: a.c2,
                        },
                    );
                    f.kind = FormulaKind::Array {
                        range: range.to_string().into(),
                    };
                }
            }
        }
        if let Some(a) = spill {
            for rr in a.r1..=a.r2 {
                for cc in a.c1..=a.c2 {
                    if (rr, cc) == (r, c) {
                        continue;
                    }
                    let v = to_cell_value(&fw.value(si, rr, cc));
                    let cell = ws.cells.entry((rr, cc)).or_insert_with(Cell::default);
                    if cell.formula.is_none() {
                        cell.value = v;
                    }
                }
            }
        }
    }
}
