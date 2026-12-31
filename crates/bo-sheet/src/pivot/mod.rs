//! PivotTables (ECMA-376 Part 1, §18.10): a pivot cache built from a source
//! range, and the report written into the sheet as ordinary cells.
//!
//! Report filters (page fields, §18.10.1 `pageFields`) sit above the body. The
//! body is computed by [`compute`] (subtotals, grand totals, compact / outline
//! / tabular layouts, grouping, calculated fields, "show values as", sorting
//! and filters) and formatted with the pivot style ([`style`]). The
//! [`PivotTable`] summary keeps `location`, the `firstHeaderRow` /
//! `firstDataRow` / `firstDataCol` offsets (§18.10.1.49) and the `rowItems` /
//! `colItems` lines in step with the cells written.

mod calc;
pub(crate) mod compute;
pub mod drill;
pub(crate) mod formula_info;
pub use formula_info::{active_field, ActiveField};
mod group;
pub mod pages;
pub mod style;
mod style_table;

pub use compute::{ColKind, Layout, RowKind};

use crate::cells::resolve_ref;
use bo_formula::DateSystem;
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, CellXf, PivotCache, PivotCacheField, PivotDataField,
    PivotFieldFilter, PivotFieldGroup, PivotFieldOptions, PivotFilter, PivotFunction, PivotGroupBy,
    PivotItemKey, PivotLayout, PivotRangeGroup, PivotShowAs, PivotStyleInfo, PivotTable, Workbook,
    Worksheet, MAX_COLS, MAX_ROWS,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Maximum number of source cells read into a cache.
const MAX_SOURCE_CELLS: u64 = 16_777_216;

/// Captions written into report cells (localized by the host).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PivotLabels {
    /// Caption of the grand total row and column (`grandTotalCaption`).
    pub grand_total: String,
    /// Header of the one value column in the classic layout.
    pub total: String,
    /// `dataCaption` and the header of several value fields.
    pub values: String,
    /// Report filter showing every item.
    pub all: String,
    /// Report filter showing several items.
    pub multiple: String,
    /// Label of the blank item.
    pub blank: String,
    /// Header of an unnamed source column (followed by its number).
    pub column: String,
    /// Prefix of new pivot table names (followed by a number).
    pub name: String,
    /// Grand total of one of several value fields; `{value}` is replaced by its name.
    pub total_of: String,
    /// Subtotal caption; `{item}` is replaced by the item.
    pub subtotal: String,
    /// Header of the row label column (compact layout).
    pub row_labels: String,
    /// Header above the column items (compact layout).
    pub col_labels: String,
    /// Short month names (date grouping), January first.
    pub months: Vec<String>,
    /// Quarter caption; `{n}` is replaced by 1–4.
    pub quarter: String,
    /// Names of the grouping fields added for years / quarters / months.
    pub years_field: String,
    /// Name of the grouping field holding quarters.
    pub quarters_field: String,
    /// Name of the grouping field holding months.
    pub months_field: String,
    /// Name of the grouping field holding days (finer parts selected too).
    pub days_field: String,
    /// Name of the grouping field holding hours.
    pub hours_field: String,
    /// Name of the grouping field holding minutes.
    pub minutes_field: String,
    /// Caption of a manual group; `{n}` is replaced by its number.
    pub group: String,
    /// Today's serial in the workbook's date system, for relative date
    /// filters (`today`, `thisMonth`, …); set by the engine from its clock.
    #[serde(skip)]
    pub today: Option<f64>,
    /// Locale of shown texts (table slicers filtering data model pivot tables).
    #[serde(skip)]
    pub locale: Option<crate::numfmt::Locale>,
}

impl Default for PivotLabels {
    fn default() -> Self {
        PivotLabels {
            grand_total: "Grand Total".into(),
            total: "Total".into(),
            total_of: "Total {value}".into(),
            values: "Values".into(),
            all: "(All)".into(),
            multiple: "(Multiple Items)".into(),
            blank: "(blank)".into(),
            column: "Column".into(),
            name: "Pivot".into(),
            subtotal: "{item} Total".into(),
            row_labels: "Row Labels".into(),
            col_labels: "Column Labels".into(),
            months: [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            quarter: "Qtr{n}".into(),
            years_field: "Years".into(),
            quarters_field: "Quarters".into(),
            months_field: "Months".into(),
            days_field: "Days".into(),
            hours_field: "Hours".into(),
            minutes_field: "Minutes".into(),
            group: "Group{n}".into(),
            today: None,
            locale: None,
        }
    }
}

/// Fields placed in the areas of a pivot table and its report settings.
#[derive(Debug, Clone, PartialEq)]
pub struct PivotSpec {
    /// Cache field indexes placed in the row area, outermost first (`rowFields`).
    pub rows: Vec<u32>,
    /// Cache field indexes placed in the column area, outermost first (`colFields`).
    pub cols: Vec<u32>,
    /// Value fields with their summary function (`dataFields`).
    pub values: Vec<PivotDataField>,
    /// Report filters (`pageFields`) and their selected items.
    pub filters: Vec<PivotFilter>,
    /// Per cache field settings (subtotals, sorting, blank rows, …).
    pub fields: Vec<PivotFieldOptions>,
    /// Compact, outline or tabular form of the report.
    pub layout: PivotLayout,
    /// Show the grand total column at the right (`rowGrandTotals`).
    pub row_grand_totals: bool,
    /// Show the grand total row at the bottom (`colGrandTotals`).
    pub col_grand_totals: bool,
    /// Label / value filters applied to fields (`autoFilter` in `pivotField`).
    pub field_filters: Vec<PivotFieldFilter>,
    /// Style name and banding flags (`pivotTableStyleInfo`, §18.10.1.82).
    pub style: Option<PivotStyleInfo>,
    /// Several value fields are listed down the rows (`dataOnRows`, §18.10.1.73).
    pub data_on_rows: bool,
    /// Place of the values among the row fields; `None` = innermost (`dataPosition`).
    pub data_position: Option<u32>,
    /// Classic layout (`gridDropZones`): a line for the column area even when it is empty. Read
    /// from the report options, [`PivotSpec::apply`] leaves those alone.
    pub classic: bool,
    /// Fields a slicer filters: their hidden items filter the records even when the field is
    /// on no axis. Not stored in the pivot table; set from the workbook's slicers when the
    /// report is computed.
    pub slicer_fields: Vec<u32>,
}

impl Default for PivotSpec {
    fn default() -> Self {
        PivotSpec {
            rows: Vec::new(),
            cols: Vec::new(),
            values: Vec::new(),
            filters: Vec::new(),
            fields: Vec::new(),
            layout: PivotLayout::Tabular,
            row_grand_totals: true,
            col_grand_totals: true,
            field_filters: Vec::new(),
            style: None,
            data_on_rows: false,
            data_position: None,
            classic: false,
            slicer_fields: Vec::new(),
        }
    }
}

impl PivotSpec {
    /// The areas and settings of an existing pivot table.
    pub fn of(pt: &PivotTable) -> PivotSpec {
        PivotSpec {
            rows: pt.rows.clone(),
            cols: pt.cols.clone(),
            values: pt.values.clone(),
            filters: pt.filters.clone(),
            fields: pt.fields.clone(),
            layout: pt.layout,
            row_grand_totals: pt.row_grand_totals,
            col_grand_totals: pt.col_grand_totals,
            field_filters: pt.field_filters.clone(),
            style: pt.style.clone(),
            data_on_rows: pt.data_on_rows,
            data_position: pt.data_position,
            classic: pt.options.grid_drop_zones,
            slicer_fields: Vec::new(),
        }
    }

    /// [`PivotSpec::of`] with the fields the workbook's slicers filter in `pt`.
    pub fn of_in(wb: &Workbook, pt: &PivotTable) -> PivotSpec {
        let mut spec = PivotSpec::of(pt);
        spec.slicer_fields = crate::slicer::fields_of(wb, pt);
        spec
    }

    /// Copy the areas and settings into `pt`.
    pub fn apply(&self, pt: &mut PivotTable) {
        pt.rows.clone_from(&self.rows);
        pt.cols.clone_from(&self.cols);
        pt.values.clone_from(&self.values);
        pt.filters.clone_from(&self.filters);
        pt.fields.clone_from(&self.fields);
        pt.layout = self.layout;
        pt.row_grand_totals = self.row_grand_totals;
        pt.col_grand_totals = self.col_grand_totals;
        pt.field_filters.clone_from(&self.field_filters);
        pt.style.clone_from(&self.style);
        pt.data_on_rows = self.data_on_rows;
        pt.data_position = self.data_position;
    }

    /// Settings of cache field `f`.
    pub fn field(&self, f: u32) -> PivotFieldOptions {
        self.fields.get(f as usize).cloned().unwrap_or_default()
    }
}

/// The style of new pivot tables.
pub fn default_style() -> PivotStyleInfo {
    PivotStyleInfo {
        name: style::DEFAULT_STYLE.into(),
        show_row_headers: true,
        show_col_headers: true,
        show_row_stripes: false,
        show_col_stripes: false,
        show_last_column: true,
    }
}

/// Plain text of a value (headers, item labels in the field list).
pub fn value_text(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{n:.0}")
            } else {
                format!("{n}")
            }
        }
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::Error(e) => e.as_str().to_owned(),
        CellValue::Date(d) => d.clone(),
        other => other.as_text().unwrap_or_default(),
    }
}

/// Field names (header row) and records of a source range.
pub fn source_data(
    ws: &Worksheet,
    range: CellRange,
    labels: &PivotLabels,
) -> Result<(Vec<String>, Vec<Vec<CellValue>>), String> {
    if u64::from(range.rows()) * u64::from(range.cols()) > MAX_SOURCE_CELLS {
        return Err("source range too large".into());
    }
    let mut names: Vec<String> = Vec::with_capacity(range.cols() as usize);
    for c in range.first.col..=range.last.col {
        let raw = ws
            .cell(range.first.row, c)
            .map(|cell| value_text(&cell.value))
            .unwrap_or_default();
        let base = if raw.trim().is_empty() {
            format!("{}{}", labels.column, c - range.first.col + 1)
        } else {
            raw.trim().to_owned()
        };
        // Cache field names are unique (§18.10.1.3).
        let mut name = base.clone();
        let mut n = 2;
        while names
            .iter()
            .any(|x| x.to_lowercase() == name.to_lowercase())
        {
            name = format!("{base}{n}");
            n += 1;
        }
        names.push(name);
    }
    // One pass over the rows of the range (no tree lookup per cell).
    let width = range.cols() as usize;
    let (c0, c1) = (range.first.col, range.last.col);
    let first = range.first.row + 1;
    let mut records: Vec<Vec<CellValue>> = Vec::new();
    if first <= range.last.row {
        for (&(r, c), cell) in ws.cells.range((first, c0)..=(range.last.row, c1)) {
            if c < c0 || c > c1 {
                continue;
            }
            let i = (r - first) as usize;
            while records.len() <= i {
                records.push(vec![CellValue::Empty; width]);
            }
            records[i][(c - c0) as usize] = match &cell.value {
                CellValue::RichText(_) => CellValue::Text(cell.value.as_text().unwrap_or_default()),
                v => v.clone(),
            };
        }
    }
    // Trailing blank rows of a whole-column selection are not records.
    while records
        .last()
        .is_some_and(|r| r.iter().all(|v| matches!(v, CellValue::Empty)))
    {
        records.pop();
    }
    Ok((names, records))
}

/// Number format of every source column: that of its first number (0 = General).
pub fn source_formats(wb: &Workbook, sheet: usize, range: CellRange) -> Vec<u32> {
    let width = range.cols() as usize;
    let Some(ws) = wb.sheets.get(sheet) else {
        return vec![0; width];
    };
    let (c0, c1) = (range.first.col, range.last.col);
    let mut out: Vec<Option<u32>> = vec![None; width];
    let mut left = width;
    let first = range.first.row + 1;
    if first <= range.last.row {
        for (&(_, c), cell) in ws.cells.range((first, c0)..=(range.last.row, c1)) {
            if c < c0 || c > c1 {
                continue;
            }
            let slot = &mut out[(c - c0) as usize];
            if slot.is_none() && matches!(cell.value, CellValue::Number(_)) {
                if let Some(x) = wb.styles.xf(cell.style) {
                    *slot = Some(x.num_fmt_id);
                    left -= 1;
                    if left == 0 {
                        break;
                    }
                }
            }
        }
    }
    out.into_iter().map(|x| x.unwrap_or(0)).collect()
}

/// Cache fields with their distinct items in display order.
///
/// Fields are independent: on native targets they are collected on scoped threads
/// (one per field, at most the available parallelism); WebAssembly builds stay
/// single-threaded.
pub fn cache_fields(names: &[String], records: &[Vec<CellValue>]) -> Vec<PivotCacheField> {
    let field = |i: usize| PivotCacheField {
        name: names[i].clone(),
        items: distinct_items(records, i),
        ..PivotCacheField::default()
    };
    #[cfg(not(target_arch = "wasm32"))]
    if records.len() >= 50_000 && names.len() > 1 {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        if threads > 1 {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let done: std::sync::Mutex<Vec<Option<PivotCacheField>>> =
                std::sync::Mutex::new((0..names.len()).map(|_| None).collect());
            std::thread::scope(|s| {
                for _ in 0..threads.min(names.len()) {
                    s.spawn(|| loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if i >= names.len() {
                            break;
                        }
                        let f = field(i);
                        if let Ok(mut out) = done.lock() {
                            out[i] = Some(f);
                        }
                    });
                }
            });
            let out = done.into_inner().unwrap_or_default();
            if out.len() == names.len() && out.iter().all(Option::is_some) {
                return out.into_iter().flatten().collect();
            }
        }
    }
    (0..names.len()).map(field).collect()
}

/// Distinct values of column `i` of the records, in display order
/// (`pivot_item_cmp`: numbers ascending, then text case-insensitively, booleans,
/// errors, blank); each item is the value's first occurrence.
///
/// Exact texts are deduplicated as borrowed strings (no key built per record);
/// each distinct text then gets its lower-cased key once and the keys are sorted
/// with an inline 8-byte prefix, so most comparisons do not read the strings. A
/// column of a million distinct texts needs no allocation per record beyond its
/// key, and no per-comparison key.
pub(crate) fn distinct_items(records: &[Vec<CellValue>], i: usize) -> Vec<CellValue> {
    use std::borrow::Cow;
    /// Lower-cased item key, borrowed when the text is already lower-case ASCII.
    fn key(s: &str) -> Cow<'_, str> {
        if s.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase()) {
            Cow::Borrowed(s)
        } else {
            Cow::Owned(s.to_lowercase())
        }
    }
    let empty = CellValue::Empty;
    let mut nums: Vec<(f64, u32)> = Vec::new();
    let mut texts: HashMap<&str, u32> = HashMap::new();
    let mut bools: [Option<u32>; 2] = [None, None];
    let mut errors: Vec<(&str, u32)> = Vec::new();
    let mut blank: Option<u32> = None;
    // Values whose text is computed (rich text): owned, kept apart.
    let mut owned: Vec<(String, u32)> = Vec::new();
    for (ri, rec) in records.iter().enumerate() {
        let ri = ri as u32;
        if ri == 4096 && texts.len() > 2048 {
            // Mostly distinct texts: size the table once instead of regrowing it.
            texts.reserve(records.len() - texts.len());
        }
        match rec.get(i).unwrap_or(&empty) {
            CellValue::Empty => {
                blank.get_or_insert(ri);
            }
            // -0 and 0 are one item.
            CellValue::Number(n) => nums.push((if *n == 0.0 { 0.0 } else { *n }, ri)),
            CellValue::Bool(b) => {
                bools[usize::from(*b)].get_or_insert(ri);
            }
            CellValue::Error(e) => {
                if !errors.iter().any(|(x, _)| *x == e.as_str()) {
                    errors.push((e.as_str(), ri));
                }
            }
            CellValue::Text(s) | CellValue::Date(s) => {
                texts.entry(s).or_insert(ri);
            }
            v @ CellValue::RichText(_) => owned.push((v.as_text().unwrap_or_default(), ri)),
        }
    }
    nums.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    nums.dedup_by(|b, a| a.0 == b.0);
    let prefix = |s: &str| {
        let mut b = [0u8; 8];
        let n = s.len().min(8);
        b[..n].copy_from_slice(&s.as_bytes()[..n]);
        u64::from_be_bytes(b)
    };
    let mut keyed: Vec<(u64, Cow<'_, str>, u32)> = texts
        .into_iter()
        .chain(owned.iter().map(|(s, ri)| (s.as_str(), *ri)))
        .map(|(s, ri)| {
            let k = key(s);
            (prefix(&k), k, ri)
        })
        .collect();
    // (prefix, key) orders as the key; the first occurrence of a key is kept.
    keyed.sort_unstable();
    keyed.dedup_by(|b, a| a.1 == b.1);
    errors.sort_unstable();
    let value = |ri: u32| -> CellValue { records[ri as usize].get(i).unwrap_or(&empty).clone() };
    let mut items = Vec::with_capacity(nums.len() + keyed.len() + errors.len() + 3);
    items.extend(nums.iter().map(|(_, ri)| value(*ri)));
    items.extend(keyed.iter().map(|(_, _, ri)| value(*ri)));
    items.extend(bools.iter().flatten().map(|ri| value(*ri)));
    items.extend(errors.iter().map(|(_, ri)| value(*ri)));
    items.extend(blank.map(value));
    items
}

/// Items of a cache field as an axis shows them: its group captions when
/// grouped (§18.10.1.37 `groupItems`), otherwise its shared items.
pub fn axis_items(f: &PivotCacheField) -> &[CellValue] {
    match &f.group {
        Some(g) if g.range.is_some() || !g.discrete.is_empty() => &g.items,
        _ => &f.items,
    }
}

/// Items of cache field `f`, see [`axis_items`]; empty for an unknown field.
fn axis_values(cache: &PivotCache, f: u32) -> &[CellValue] {
    cache.fields.get(f as usize).map_or(&[], axis_items)
}

/// What [`drill_pivot`] does with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrillState {
    /// Show what is below it.
    Expand,
    /// Show only its own line.
    Collapse,
    /// The other way round.
    #[default]
    Toggle,
}

/// Expand or collapse items of a pivot table (§18.10.1.45 `item/@sd`): the item with its label
/// at a cell, or every item of an outer field. Returns the cache field.
pub fn drill_pivot(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    target: drill::DrillTarget,
    state: DrillState,
    labels: &PivotLabels,
) -> Result<u32, String> {
    let pt = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .ok_or("no such pivot table")?;
    let cache = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == pt.cache_id)
        .ok_or("pivot cache missing")?;
    let (field, list) =
        drill::change(pt, cache, target, state).ok_or("nothing to expand or collapse here")?;
    let mut spec = PivotSpec::of(pt);
    let i = field as usize;
    if spec.fields.len() <= i {
        spec.fields.resize(i + 1, PivotFieldOptions::default());
    }
    spec.fields[i].collapsed = list;
    update_pivot(wb, sheet, index, &spec, labels)?;
    Ok(field)
}

/// Caption of a data field.
pub fn value_name(cache: &PivotCache, d: &PivotDataField) -> String {
    d.caption(cache)
}

/// Compute the report of `spec` over `cache` (1900 date system).
pub fn layout(
    cache: &PivotCache,
    spec: &PivotSpec,
    labels: &PivotLabels,
) -> Result<Layout, String> {
    layout_in(cache, spec, labels, DateSystem::Date1900)
}

/// Compute the report of `spec` over `cache` with the workbook's date system.
pub fn layout_in(
    cache: &PivotCache,
    spec: &PivotSpec,
    labels: &PivotLabels,
    sys: DateSystem,
) -> Result<Layout, String> {
    compute::Engine::new(cache, spec, labels, sys)?.layout()
}

/// The sheet area a pivot table's cells occupy (body plus report filters).
pub fn occupied(pt: &PivotTable) -> CellRange {
    let p = pt.filters.len() as u32;
    let top = if p > 0 {
        pt.location.first.row.saturating_sub(p + 1)
    } else {
        pt.location.first.row
    };
    let right = if p > 0 {
        pt.location.last.col.max(pt.location.first.col + 1)
    } else {
        pt.location.last.col
    };
    CellRange::new(
        CellRef::new(top, pt.location.first.col),
        CellRef::new(pt.location.last.row, right.min(MAX_COLS - 1)),
    )
}

/// Source sheet and range of a cache.
pub fn cache_source(wb: &Workbook, cache: &PivotCache) -> Option<(usize, CellRange)> {
    if let Some(name) = &cache.source_name {
        if let Some(t) = wb.sheets.iter().enumerate().find_map(|(i, s)| {
            s.tables
                .iter()
                .find(|t| bo_formula::same_name(&t.name, name))
                .map(|t| (i, t.range))
        }) {
            return Some(t);
        }
        return resolve_ref(wb, 0, name);
    }
    let sheet = cache.source_sheet.as_deref()?;
    let si = wb
        .sheets
        .iter()
        .position(|s| s.name.to_lowercase() == sheet.to_lowercase())?;
    Some((si, CellRange::parse(cache.source_ref.as_deref()?)?))
}

pub(crate) fn date_system(wb: &Workbook) -> DateSystem {
    if wb.date1904 {
        DateSystem::Date1904
    } else {
        DateSystem::Date1900
    }
}

/// Number format of the value cells of `d` (§18.10.1.21 `numFmtId`): its own,
/// a percentage for ratio calculations, otherwise the source field's.
pub fn value_format(cache: &PivotCache, d: &PivotDataField) -> u32 {
    if let Some(id) = d.num_fmt_id {
        return id;
    }
    if d.show_as.is_percentage() {
        return 10; // 0.00% (§18.8.30 built-in id 10)
    }
    let counts = matches!(d.function, PivotFunction::Count | PivotFunction::CountNums);
    let plain = matches!(
        d.show_as,
        PivotShowAs::Index | PivotShowAs::RankAscending | PivotShowAs::RankDescending
    );
    if counts || plain {
        return 0;
    }
    cache
        .fields
        .get(d.field as usize)
        .map_or(0, |f| f.num_fmt_id)
}

/// Write the report of pivot `index` of `sheet` into its cells (clearing the
/// area it occupied before) and update its location.
/// The report options that change cells (§18.10.1.73): captions of error and empty value
/// cells, the captions of the row and column fields (`showHeaders`) and the compact
/// indent per level (`indent`).
pub(crate) fn apply_options(lay: &mut compute::Layout, o: &bo_model::sheet::PivotOptions) {
    let pr = lay.page_rows;
    if !o.show_headers {
        // The captions of the row fields stand in the last heading row, those of the column
        // fields in the first one, when there is more than one; in every layout.
        let (head, data) = (lay.first_data_row, lay.first_data_col);
        lay.cells.retain(|(r, c, _)| {
            let row_caption = *r + 1 == pr + head && *c < data;
            let col_caption = head > 1 && *r == pr && *c >= data;
            !(row_caption || col_caption)
        });
    }
    let value_cell = |lay: &compute::Layout, r: u32, c: u32| {
        r >= pr
            && lay.value_rows.iter().any(|(vr, _)| *vr + pr == r)
            && lay.data_cols.iter().any(|(dc, _)| *dc == c)
    };
    if o.show_error {
        let caption = o.error_caption.clone();
        let cells = std::mem::take(&mut lay.cells);
        lay.cells = cells
            .into_iter()
            .filter_map(|(r, c, v)| {
                if matches!(v, CellValue::Error(_)) && value_cell(lay, r, c) {
                    (!caption.is_empty()).then(|| (r, c, CellValue::Text(caption.clone())))
                } else {
                    Some((r, c, v))
                }
            })
            .collect();
    }
    if o.show_missing && !o.missing_caption.is_empty() {
        let have: std::collections::HashSet<(u32, u32)> =
            lay.cells.iter().map(|(r, c, _)| (*r, *c)).collect();
        let mut add = Vec::new();
        for (vr, _) in &lay.value_rows {
            for (dc, _) in &lay.data_cols {
                if !have.contains(&(vr + pr, *dc)) {
                    add.push((vr + pr, *dc, CellValue::Text(o.missing_caption.clone())));
                }
            }
        }
        lay.cells.extend(add);
    }
    if o.indent != 1 {
        for e in &mut lay.indents {
            e.2 *= o.indent;
        }
        lay.indents.retain(|e| e.2 > 0);
    }
}

fn render(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = wb.sheets[sheet]
        .pivots
        .get(index)
        .map(|p| p.cache_id)
        .ok_or("no such pivot table")?;
    // A pivot table over the data model: its cache is rebuilt from the model first.
    let model = if crate::datamodel::pivot::is_model_cache(wb, cache_id) {
        Some(crate::datamodel::pivot::sync(wb, cache_id, labels)?)
    } else {
        None
    };
    let pt = wb.sheets[sheet].pivots[index].clone();
    let cache = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == pt.cache_id)
        .ok_or("pivot cache missing")?;
    let mut lay = match &model {
        Some(m) => {
            let spec = PivotSpec::of_in(wb, &pt);
            compute::Engine::with_measures(cache, &spec, labels, date_system(wb), Some(m))?
                .layout()?
        }
        None => layout_in(cache, &PivotSpec::of_in(wb, &pt), labels, date_system(wb))?,
    };
    apply_options(&mut lay, &pt.options);
    let value_fmt: Vec<u32> = pt.values.iter().map(|d| value_format(cache, d)).collect();
    let label_fmt: Vec<u32> = cache
        .fields
        .iter()
        .map(|f| {
            let grouped = f
                .group
                .as_ref()
                .is_some_and(|g| g.range.is_some() || !g.discrete.is_empty());
            if grouped {
                0
            } else {
                f.num_fmt_id
            }
        })
        .collect();
    let old = occupied(&pt);
    // The report starts at the old page-field area's top-left.
    let top = old.first;
    let body_top = top.row + lay.page_rows;
    if u64::from(body_top) + u64::from(lay.height) > u64::from(MAX_ROWS)
        || u64::from(top.col) + u64::from(lay.width) > u64::from(MAX_COLS)
    {
        return Err("pivot table does not fit in the sheet".into());
    }
    let mut xf_of: HashMap<u32, u32> = HashMap::new();
    let mut style_for = |wb: &mut Workbook, id: u32| -> u32 {
        if id == 0 {
            return 0;
        }
        *xf_of.entry(id).or_insert_with(|| {
            wb.styles.add_xf(CellXf {
                num_fmt_id: id,
                xf_id: Some(0),
                apply_number_format: Some(true),
                ..CellXf::default()
            })
        })
    };
    let data_style: HashMap<u32, u32> = lay
        .data_cols
        .iter()
        .map(|(c, vi)| (*c, style_for(wb, value_fmt.get(*vi).copied().unwrap_or(0))))
        .collect();
    // Value fields on rows: the number format follows the row.
    let row_style: HashMap<u32, u32> = lay
        .data_rows
        .iter()
        .map(|(r, vi)| {
            (
                lay.page_rows + r,
                style_for(wb, value_fmt.get(*vi).copied().unwrap_or(0)),
            )
        })
        .collect();
    let mut label_style: HashMap<(u32, u32), u32> = HashMap::new();
    for (r, c, f) in &lay.label_fields {
        let id = label_fmt.get(*f as usize).copied().unwrap_or(0);
        if id != 0 {
            let s = style_for(wb, id);
            label_style.insert((lay.page_rows + r, *c), s);
        }
    }
    let ws = &mut wb.sheets[sheet];
    let new_area = CellRange::new(
        top,
        CellRef::new(
            body_top + lay.height - 1,
            top.col + lay.width.max(if lay.page_rows > 0 { 2 } else { 1 }) - 1,
        ),
    );
    for area in [old, new_area] {
        clear_area(ws, area);
    }
    for (r, c, v) in &lay.cells {
        let style = if *r >= lay.page_rows + lay.first_data_row && *c >= lay.first_data_col {
            row_style
                .get(r)
                .or_else(|| data_style.get(c))
                .copied()
                .unwrap_or(0)
        } else {
            label_style.get(&(*r, *c)).copied().unwrap_or(0)
        };
        ws.cells.insert(
            (top.row + r, top.col + c),
            Cell::new(v.clone()).with_style(style),
        );
    }
    let pt = &mut ws.pivots[index];
    pt.location = CellRange::new(
        CellRef::new(body_top, top.col),
        CellRef::new(body_top + lay.height - 1, top.col + lay.width - 1),
    );
    pt.first_header_row = lay.first_header_row;
    pt.first_data_row = lay.first_data_row;
    pt.first_data_col = lay.first_data_col;
    pt.data_on_rows = pt.data_on_rows && pt.values.len() > 1;
    // Innermost is the default place; the row lines written below follow it.
    let rows = pt.rows.len();
    pt.data_position = pt
        .data_position
        .filter(|p| pt.data_on_rows && (*p as usize) < rows);
    pt.data_caption.clone_from(&labels.values);
    pt.row_items.clone_from(&lay.row_items);
    pt.col_items.clone_from(&lay.col_items);
    pt.dirty = true;
    let style_info = pt.style.clone();
    let body = CellRef::new(body_top, top.col);
    style::apply(wb, sheet, body, &lay, style_info.as_ref());
    // Compact layout: inner item labels are indented (§18.10.1.73 `indent`).
    for (r, c, level) in &lay.indents {
        let at = CellRef::new(body_top + r, top.col + c);
        crate::style::apply_patch(
            wb,
            sheet,
            CellRange::single(at),
            &crate::style::StylePatch {
                indent: Some(*level),
                h_align: Some("left".into()),
                ..crate::style::StylePatch::default()
            },
        );
    }
    // Report filter names in bold, where no style of the workbook says how they look.
    let own = (style_info.as_ref()).is_some_and(|i| style::own_style(wb, i).is_some());
    if lay.page_rows > 0 && !own {
        crate::style::apply_patch(
            wb,
            sheet,
            CellRange::new(top, CellRef::new(top.row + lay.page_rows - 2, top.col)),
            &crate::style::StylePatch {
                bold: Some(true),
                ..crate::style::StylePatch::default()
            },
        );
    }
    // Pivot charts follow the report.
    crate::chart::sync_pivot_charts(wb, sheet);
    // Pivot conditional formats scoped to the values follow the data area.
    crate::cf_manage::sync_pivot(&mut wb.sheets[sheet], index);
    Ok(())
}

/// Point the pivot charts of pivot `name` on sheet `from` at sheet `to`
/// (`None`: the pivot is gone and the charts become ordinary charts).
fn retarget_pivot_charts(wb: &mut Workbook, from: &str, name: &str, to: Option<&str>) {
    for ws in &mut wb.sheets {
        for c in &mut ws.charts {
            let hit = c.pivot_ref().is_some_and(|(s, n)| {
                s.to_lowercase() == from.to_lowercase() && n.to_lowercase() == name.to_lowercase()
            });
            if hit {
                c.pivot_source = to.map(|t| crate::chart::pivot_source_name(t, name));
                c.dirty = true;
            }
        }
    }
}

/// Create a pivot table over `source` (header row included) of `src_sheet`,
/// with its top-left (report filters included) at `dest` of `dest_sheet`.
/// Returns the index of the pivot table in the destination sheet.
#[allow(clippy::too_many_arguments)]
pub fn create_pivot(
    wb: &mut Workbook,
    src_sheet: usize,
    source: CellRange,
    dest_sheet: usize,
    dest: CellRef,
    spec: &PivotSpec,
    labels: &PivotLabels,
) -> Result<usize, String> {
    let ws = wb.sheets.get(src_sheet).ok_or("no such sheet")?;
    if dest_sheet >= wb.sheets.len() {
        return Err("no such sheet".into());
    }
    if source.rows() < 1 {
        return Err("empty source".into());
    }
    if dest_sheet == src_sheet && source.contains(dest) {
        return Err("the pivot table would overlap its source".into());
    }
    // A pivot table over the source of another one uses that one's cache: both show the
    // same snapshot of the data and share groupings and calculated fields (§18.10.1.67:
    // several pivot tables may reference one cache definition).
    let shared = shareable_cache(wb, src_sheet, source);
    let cache_id = if let Some((id, loaded)) = shared {
        if !loaded {
            refresh_cache(wb, id, labels, None)?;
        }
        id
    } else {
        let (names, records) = source_data(ws, source, labels)?;
        let source_name = ws.name.clone();
        let formats = source_formats(wb, src_sheet, source);
        let cache_id = wb
            .pivot_caches
            .iter()
            .map(|c| c.cache_id + 1)
            .max()
            .unwrap_or(1)
            .max(1);
        let mut fields = cache_fields(&names, &records);
        for (f, id) in fields.iter_mut().zip(formats) {
            f.num_fmt_id = id;
        }
        wb.pivot_caches.push(PivotCache {
            cache_id,
            source_sheet: Some(source_name),
            source_ref: Some(source.to_string()),
            fields,
            records: records.into(),
            dirty: true,
            ..PivotCache::default()
        });
        cache_id
    };
    let name = new_pivot_name(wb, labels);
    let mut pt = PivotTable {
        name,
        cache_id,
        location: CellRange::single(dest),
        data_caption: labels.values.clone(),
        dirty: true,
        ..PivotTable::default()
    };
    spec.apply(&mut pt);
    if pt.style.is_none() {
        pt.style = Some(default_style());
    }
    // Filters are set after placement so the page-field rows go below `dest`.
    let p = spec.filters.len() as u32;
    if p > 0 {
        pt.location = CellRange::single(CellRef::new(dest.row + p + 1, dest.col));
    }
    let ws = &mut wb.sheets[dest_sheet];
    ws.pivots.push(pt);
    let index = ws.pivots.len() - 1;
    if let Err(e) = render(wb, dest_sheet, index, labels) {
        wb.sheets[dest_sheet].pivots.pop();
        if shared.is_none() {
            wb.pivot_caches.retain(|c| c.cache_id != cache_id);
        }
        return Err(e);
    }
    Ok(index)
}

/// The cache a new pivot table over `source` of `src_sheet` would share: a worksheet cache
/// of exactly that range that a pivot table uses. The flag tells whether its records are
/// loaded and its fields still are the columns of the source (otherwise the cache is
/// refreshed from the source first: a cache read from a file, or one whose source headers
/// changed since).
#[must_use]
pub fn shareable_cache(wb: &Workbook, src_sheet: usize, source: CellRange) -> Option<(u32, bool)> {
    let ws = wb.sheets.get(src_sheet)?;
    let name = &ws.name;
    let range = source.to_string();
    // The source columns of a cache are its fields that are neither grouping nor calculated
    // fields, in column order.
    let current = |c: &PivotCache| {
        let columns: Vec<&PivotCacheField> = c.fields.iter().filter(|f| !f.derived).collect();
        let width = (source.last.col - source.first.col + 1) as usize;
        columns.len() == width
            && columns.iter().enumerate().all(|(k, f)| {
                let header = ws
                    .cell(source.first.row, source.first.col + k as u32)
                    .map(|x| value_text(&x.value))
                    .unwrap_or_default();
                // An empty header gets a generated name.
                header.trim().is_empty() || header.to_lowercase() == f.name.to_lowercase()
            })
    };
    wb.pivot_caches
        .iter()
        .find(|c| {
            !c.model
                && c.source_name.is_none()
                && c.source_sheet
                    .as_ref()
                    .is_some_and(|s| s.to_lowercase() == name.to_lowercase())
                && c.source_ref
                    .as_ref()
                    .is_some_and(|r| r.replace('$', "").eq_ignore_ascii_case(&range))
                && !users(wb, c.cache_id).is_empty()
        })
        .map(|c| (c.cache_id, c.dirty && current(c)))
}

/// Show the source records behind the pivot table value cell at `row`, `col` of `sheet` on a
/// new sheet named `name` and a number (the header row, then one row per record; a subtotal
/// or grand total cell lists every record it totals). Returns the index of the new sheet.
///
/// # Errors
/// The cell is not a value cell of a pivot table, the pivot table is over the data model, or
/// its source cannot be read.
pub fn drill_down(
    wb: &mut Workbook,
    sheet: usize,
    row: u32,
    col: u32,
    name: &str,
    labels: &PivotLabels,
) -> Result<usize, String> {
    let no_cell = "select a value cell of the pivot table";
    let index = wb
        .sheets
        .get(sheet)
        .and_then(|ws| pivot_at(ws, row, col))
        .ok_or(no_cell)?;
    let cache_id = wb.sheets[sheet].pivots[index].cache_id;
    refuse_model(wb, cache_id)?;
    // The records of a cache read from a file are loaded from its source; the report is
    // rendered again and stays where it is.
    ensure_records(wb, sheet, index, labels)?;
    let pt = &wb.sheets[sheet].pivots[index];
    let body = pt.location.first;
    if row < body.row || col < body.col {
        return Err(no_cell.into());
    }
    let cache = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == cache_id)
        .ok_or("pivot cache missing")?;
    let spec = PivotSpec::of_in(wb, pt);
    let records = compute::Engine::new(cache, &spec, labels, date_system(wb))?
        .detail(row - body.row, col - body.col)?;
    if records.is_empty() {
        return Err("the cell has no source records".into());
    }
    // Source columns only: grouping fields and calculated fields have no record values.
    let columns: Vec<(usize, String, u32)> = cache
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.derived && f.formula.is_none())
        .map(|(i, f)| (i, f.name.clone(), f.num_fmt_id))
        .collect();
    let mut ws = Worksheet::new(&unique_sheet_name(wb, name));
    ws.sheet_id = wb.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0) + 1;
    let rows: Vec<Vec<CellValue>> = records
        .iter()
        .filter_map(|r| cache.records.get(*r))
        .map(|rec| {
            columns
                .iter()
                .map(|(i, _, _)| rec.get(*i).cloned().unwrap_or(CellValue::Empty))
                .collect()
        })
        .collect();
    let mut xf_of: HashMap<u32, u32> = HashMap::new();
    let styles: Vec<u32> = columns
        .iter()
        .map(|(_, _, fmt)| {
            if *fmt == 0 {
                return 0;
            }
            *xf_of.entry(*fmt).or_insert_with(|| {
                wb.styles.add_xf(CellXf {
                    num_fmt_id: *fmt,
                    xf_id: Some(0),
                    apply_number_format: Some(true),
                    ..CellXf::default()
                })
            })
        })
        .collect();
    for (c, (_, title, _)) in columns.iter().enumerate() {
        ws.cells
            .insert((0, c as u32), Cell::new(CellValue::Text(title.clone())));
    }
    for (r, rec) in rows.into_iter().enumerate() {
        for (c, v) in rec.into_iter().enumerate() {
            if !matches!(v, CellValue::Empty) {
                ws.cells
                    .insert((r as u32 + 1, c as u32), Cell::new(v).with_style(styles[c]));
            }
        }
    }
    let width = columns.len() as u32;
    wb.sheets.push(ws);
    let at = wb.sheets.len() - 1;
    if width > 0 {
        crate::style::apply_patch(
            wb,
            at,
            CellRange::new(CellRef::new(0, 0), CellRef::new(0, width - 1)),
            &crate::style::StylePatch {
                bold: Some(true),
                ..crate::style::StylePatch::default()
            },
        );
    }
    Ok(at)
}

/// `base` and the first number that makes an unused sheet name.
fn unique_sheet_name(wb: &Workbook, base: &str) -> String {
    let mut n = 1;
    loop {
        let name = format!("{base}{n}");
        if wb
            .sheets
            .iter()
            .all(|s| s.name.to_lowercase() != name.to_lowercase())
        {
            break name;
        }
        n += 1;
    }
}

/// An unused pivot table name (`labels.name` and a number).
pub(crate) fn new_pivot_name(wb: &Workbook, labels: &PivotLabels) -> String {
    let existing: Vec<String> = wb
        .sheets
        .iter()
        .flat_map(|s| s.pivots.iter().map(|p| p.name.to_lowercase()))
        .collect();
    let mut n = 1;
    loop {
        let name = format!("{}{n}", labels.name);
        if !existing.contains(&name.to_lowercase()) {
            break name;
        }
        n += 1;
    }
}

/// Write pivot `index` of `sheet` into its cells (crate-wide entry of the renderer).
pub(crate) fn render_pivot(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    labels: &PivotLabels,
) -> Result<(), String> {
    render(wb, sheet, index, labels)
}

/// Calculated items, source changes and the records of a cell are not available over the data
/// model.
fn refuse_model(wb: &Workbook, cache_id: u32) -> Result<(), String> {
    if crate::datamodel::pivot::is_model_cache(wb, cache_id) {
        return Err("not available for a pivot table over the data model".into());
    }
    Ok(())
}

/// Every pivot table using cache `cache_id`: `(sheet, index)`.
pub(crate) fn users(wb: &Workbook, cache_id: u32) -> Vec<(usize, usize)> {
    wb.sheets
        .iter()
        .enumerate()
        .flat_map(|(s, ws)| {
            ws.pivots
                .iter()
                .enumerate()
                .filter(move |(_, p)| p.cache_id == cache_id)
                .map(move |(i, _)| (s, i))
        })
        .collect()
}

/// Re-point a pivot table after the cache fields changed (`remap`: old → new).
pub(crate) fn remap_pivot(pt: &mut PivotTable, remap: &dyn Fn(u32) -> Option<u32>, new_len: usize) {
    pt.rows = pt.rows.iter().filter_map(|f| remap(*f)).collect();
    pt.cols = pt.cols.iter().filter_map(|f| remap(*f)).collect();
    pt.values = pt
        .values
        .iter()
        .filter_map(|d| {
            remap(d.field).map(|field| PivotDataField {
                field,
                base_field: remap(d.base_field).unwrap_or(0),
                ..d.clone()
            })
        })
        .collect();
    pt.filters = pt
        .filters
        .iter()
        .filter_map(|p| remap(p.field).map(|field| PivotFilter { field, ..p.clone() }))
        .collect();
    pt.field_filters = pt
        .field_filters
        .iter()
        .filter_map(|p| remap(p.field).map(|field| PivotFieldFilter { field, ..p.clone() }))
        .collect();
    let mut fields = vec![PivotFieldOptions::default(); new_len];
    for (i, o) in pt.fields.iter().enumerate() {
        if let Some(n) = remap(i as u32) {
            if let Some(slot) = fields.get_mut(n as usize) {
                *slot = o.clone();
            }
        }
    }
    while fields.last() == Some(&PivotFieldOptions::default()) {
        fields.pop();
    }
    pt.fields = fields;
    let nv = pt.values.len() as u32;
    for o in &mut pt.fields {
        o.sort_by = o.sort_by.filter(|v| *v < nv);
    }
    pt.dirty = true;
}

/// Value bounds of a field ([`group::value_bounds`]).
type Bounds = Option<(f64, f64, bool, bool)>;

/// Recompute the bounds (when automatic) and captions of every range group from the bounds of
/// the values of its base field.
fn regroup(
    fields: &mut [PivotCacheField],
    bounds: &dyn Fn(usize) -> Bounds,
    labels: &PivotLabels,
    sys: DateSystem,
) {
    for (i, field) in fields.iter_mut().enumerate() {
        let Some(g) = field.group.clone() else {
            continue;
        };
        let Some(mut r) = g.range.clone() else {
            continue;
        };
        let base = g.base.unwrap_or(i as u32) as usize;
        let Some((lo, hi, ints, blank)) = bounds(base) else {
            continue;
        };
        let (lo, hi) = if r.dates {
            group::date_bounds(lo, hi)
        } else {
            (lo, hi)
        };
        if r.auto_start {
            r.start = lo;
        }
        if r.auto_end {
            r.end = hi;
        }
        let items = group::range_items(&r, ints, blank, labels, sys);
        field.group = Some(PivotFieldGroup {
            range: Some(r),
            items,
            ..g
        });
    }
}

/// Point the manual groups at the items their base fields have now: `discretePr` (§18.10.1.26)
/// is one group per item, by position. New items show as themselves.
fn realign_groups(fields: &mut [PivotCacheField], old: &[PivotCacheField]) {
    for i in 0..fields.len() {
        let Some(mut g) = (fields[i].group.clone()).filter(|g| !g.discrete.is_empty()) else {
            continue;
        };
        let base = g.base.unwrap_or(i as u32) as usize;
        let Some(now) = fields.get(base) else {
            continue;
        };
        let name = now.name.to_lowercase();
        let Some(was) = (old.iter()).find(|f| !f.derived && f.name.to_lowercase() == name) else {
            continue;
        };
        let group_of: HashMap<PivotItemKey, u32> = (was.items.iter().zip(&g.discrete))
            .map(|(v, x)| (PivotItemKey::of(v), *x))
            .collect();
        let mut discrete = Vec::with_capacity(now.items.len());
        for v in &now.items {
            let key = PivotItemKey::of(v);
            let x = group_of.get(&key).copied().unwrap_or_else(|| {
                let at = g.items.iter().position(|x| PivotItemKey::of(x) == key);
                at.unwrap_or_else(|| {
                    g.items.push(v.clone());
                    g.items.len() - 1
                }) as u32
            });
            discrete.push(x);
        }
        g.discrete = discrete;
        fields[i].group = Some(g);
    }
}

/// [`regroup`] and [`realign_groups`] of a data model cache: the values of a field are its
/// items, which include those no record uses.
pub(crate) fn regroup_items(
    fields: &mut [PivotCacheField],
    old: &[PivotCacheField],
    labels: &PivotLabels,
    sys: DateSystem,
) {
    realign_groups(fields, old);
    let bounds: Vec<Bounds> = fields
        .iter()
        .map(|f| {
            f.group.as_ref()?;
            group::value_bounds(f.items.iter(), sys)
        })
        .collect();
    regroup(fields, &|i| bounds.get(i).copied().flatten(), labels, sys);
}

/// The cache fields a calculated field's formula names (none when it does not compile).
pub(crate) fn formula_fields(formula: &str, fields: &[PivotCacheField]) -> Vec<u32> {
    calc::compile(formula, fields).map_or_else(
        |_| Vec::new(),
        |c| c.refs.into_iter().map(|(_, f)| f).collect(),
    )
}

/// Rebuild the cache of pivot `index` from its source and re-render every
/// pivot table using it (fields are matched by name; groups and calculated
/// fields are kept).
pub fn refresh_pivot(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .map(|p| p.cache_id)
        .ok_or("no such pivot table")?;
    refresh_cache(wb, cache_id, labels, None)
}

/// [`refresh_pivot`] that hands back the cache as it was before the refresh
/// (`(index in wb.pivot_caches, cache)`, moved, not cloned) for undo. `previous` is
/// set as soon as the cache changes, even when re-rendering fails afterwards.
pub fn refresh_pivot_keeping(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    labels: &PivotLabels,
    previous: &mut Option<(usize, PivotCache)>,
) -> Result<(), String> {
    let cache_id = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .map(|p| p.cache_id)
        .ok_or("no such pivot table")?;
    refresh_cache(wb, cache_id, labels, Some(previous))
}

fn refresh_cache(
    wb: &mut Workbook,
    cache_id: u32,
    labels: &PivotLabels,
    keep: Option<&mut Option<(usize, PivotCache)>>,
) -> Result<(), String> {
    let ci = wb
        .pivot_caches
        .iter()
        .position(|c| c.cache_id == cache_id)
        .ok_or("pivot cache missing")?;
    if crate::datamodel::pivot::is_model_cache(wb, cache_id) {
        // Rebuilt from the model by every render.
        if let Some(keep) = keep {
            *keep = Some((ci, wb.pivot_caches[ci].clone()));
        }
        for (s, i) in users(wb, cache_id) {
            render(wb, s, i, labels)?;
        }
        return Ok(());
    }
    let (si, range) = cache_source(wb, &wb.pivot_caches[ci]).ok_or("pivot source not found")?;
    let (names, records) = source_data(&wb.sheets[si], range, labels)?;
    let formats = source_formats(wb, si, range);
    let sys = date_system(wb);
    // Slicers index the items of their field: their choices are kept by value.
    let slicer_choices = crate::slicer::choices(wb, cache_id);
    // Taken, not cloned: the old fields are only read (their items can be millions).
    let old = std::mem::take(&mut wb.pivot_caches[ci].fields);
    let mut fields = cache_fields(&names, &records);
    for (f, id) in fields.iter_mut().zip(formats) {
        f.num_fmt_id = id;
    }
    // Old field index → new index: database fields by name, derived fields appended.
    let mut map: Vec<Option<u32>> = vec![None; old.len()];
    for (oi, of) in old.iter().enumerate().filter(|(_, f)| !f.derived) {
        let lower = of.name.to_lowercase();
        map[oi] = fields
            .iter()
            .position(|f| f.name.to_lowercase() == lower)
            .map(|i| i as u32);
    }
    for (oi, of) in old.iter().enumerate().filter(|(_, f)| f.derived) {
        // A group field goes with the field it groups (§18.10.1.27 fieldGroup/@base).
        let base = of.group.as_ref().and_then(|g| g.base);
        if base.is_some_and(|b| map.get(b as usize).copied().flatten().is_none()) {
            continue;
        }
        map[oi] = Some(fields.len() as u32);
        fields.push(PivotCacheField {
            items: Vec::new(),
            ..of.clone()
        });
    }
    for (oi, of) in old.iter().enumerate().filter(|(_, f)| !f.derived) {
        if let Some(ni) = map[oi] {
            fields[ni as usize].group.clone_from(&of.group);
        }
    }
    for f in &mut fields {
        if let Some(g) = &mut f.group {
            g.base = g.base.and_then(|b| map.get(b as usize).copied().flatten());
            g.par = g.par.and_then(|b| map.get(b as usize).copied().flatten());
        }
    }
    realign_groups(&mut fields, &old);
    let bounds = |i: usize| {
        let values = records
            .iter()
            .map(|rec| rec.get(i).unwrap_or(&CellValue::Empty));
        group::value_bounds(values, sys)
    };
    regroup(&mut fields, &bounds, labels, sys);
    // Calculated items follow their field and stay items of it (§18.10.1.8).
    let mut calcs = wb.pivot_caches[ci].calculated_items.clone();
    calcs.retain_mut(|c| match map.get(c.field as usize).copied().flatten() {
        Some(n) => {
            c.field = n;
            true
        }
        None => false,
    });
    for c in &calcs {
        add_item(&mut fields[c.field as usize].items, &c.name);
    }
    let old_calcs = std::mem::replace(&mut wb.pivot_caches[ci].calculated_items, calcs);
    let identity = old.is_empty();
    let n_new = fields.len();
    let remap = |f: u32| -> Option<u32> {
        if identity {
            return ((f as usize) < n_new).then_some(f);
        }
        map.get(f as usize).copied().flatten()
    };
    let list = users(wb, cache_id);
    for (s, i) in &list {
        remap_pivot(&mut wb.sheets[*s].pivots[*i], &remap, n_new);
    }
    let cache = &mut wb.pivot_caches[ci];
    cache.fields = fields;
    let old_records = std::mem::replace(&mut cache.records, records.into());
    let old_dirty = std::mem::replace(&mut cache.dirty, true);
    crate::slicer::restore_choices(wb, cache_id, slicer_choices);
    let cache = &mut wb.pivot_caches[ci];
    match keep {
        Some(keep) => {
            // The cache as it was: its metadata (unchanged) with the old content.
            let fields = std::mem::take(&mut cache.fields);
            let records = std::mem::take(&mut cache.records);
            let mut prev = cache.clone();
            cache.fields = fields;
            cache.records = records;
            prev.fields = old;
            prev.records = old_records;
            prev.calculated_items = old_calcs;
            prev.dirty = old_dirty;
            *keep = Some((ci, prev));
        }
        None => crate::drop_in_background((old, old_records)),
    }
    for (s, i) in list {
        render(wb, s, i, labels)?;
    }
    crate::slicer::settle(wb, cache_id, labels)
}

/// The number of a number or date value.
pub(crate) fn number_of(wb: &Workbook, v: &CellValue) -> Option<f64> {
    group::number_of(v, date_system(wb))
}

/// The items of field `field` of cache `cache_id` some record has that passes the other filters
/// of one of the pivot tables `names`; `None` when the records are not loaded.
pub(crate) fn items_with_data(
    wb: &Workbook,
    cache_id: u32,
    field: u32,
    names: &[String],
    labels: &PivotLabels,
) -> Result<Option<HashSet<u32>>, String> {
    let Some(cache) = (wb.pivot_caches.iter())
        .find(|c| c.cache_id == cache_id && c.dirty && !c.records.is_empty())
        .filter(|_| !crate::datamodel::pivot::is_model_cache(wb, cache_id))
    else {
        return Ok(None);
    };
    let mut out = HashSet::new();
    for (s, i) in users(wb, cache_id) {
        let pt = &wb.sheets[s].pivots[i];
        if !names.contains(&pt.name) {
            continue;
        }
        let mut spec = PivotSpec::of_in(wb, pt);
        spec.filters.retain(|f| f.field != field);
        if let Some(f) = spec.fields.get_mut(field as usize) {
            f.hidden.clear();
        }
        spec.slicer_fields.push(field);
        let engine = compute::Engine::with_measures(cache, &spec, labels, date_system(wb), None)?;
        out.extend(engine.passing_items(field));
    }
    Ok(Some(out))
}

/// Refresh every pivot cache in use (each once).
pub fn refresh_all(wb: &mut Workbook, labels: &PivotLabels) -> Result<usize, String> {
    let mut ids: Vec<u32> = wb
        .sheets
        .iter()
        .flat_map(|s| s.pivots.iter().map(|p| p.cache_id))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    for id in &ids {
        refresh_cache(wb, *id, labels, None)?;
    }
    Ok(ids.len())
}

/// Load the records of a cache read from a file (its records part is opaque).
pub(crate) fn ensure_records(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    labels: &PivotLabels,
) -> Result<u32, String> {
    let cache_id = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .map(|p| p.cache_id)
        .ok_or("no such pivot table")?;
    let needs_data = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == cache_id)
        .is_none_or(|c| !c.dirty);
    if needs_data {
        refresh_cache(wb, cache_id, labels, None)?;
    }
    Ok(cache_id)
}

fn cache_mut(wb: &mut Workbook, cache_id: u32) -> Result<&mut PivotCache, String> {
    wb.pivot_caches
        .iter_mut()
        .find(|c| c.cache_id == cache_id)
        .ok_or_else(|| "pivot cache missing".to_owned())
}

/// Change the areas and settings of pivot `index` and re-render it. A cache
/// read from a file (records not loaded) is refreshed from its source first.
pub fn update_pivot(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    spec: &PivotSpec,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let nf = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == cache_id)
        .map_or(0, |c| c.fields.len() as u32);
    let ok = spec
        .rows
        .iter()
        .chain(&spec.cols)
        .chain(spec.values.iter().map(|d| &d.field))
        .chain(spec.filters.iter().map(|f| &f.field))
        .chain(spec.field_filters.iter().map(|f| &f.field))
        .all(|f| *f < nf);
    if !ok {
        return Err("unknown pivot field".into());
    }
    let old = wb.sheets[sheet].pivots[index].clone();
    // The body stays in place when report filters are added or removed; it
    // moves down only when the filters do not fit above it.
    let body = old.location.first;
    let p = spec.filters.len() as u32;
    let new_body_row = if p > 0 { body.row.max(p + 1) } else { body.row };
    // Clear the old area first (the new one may be smaller).
    let area = occupied(&old);
    {
        let ws = &mut wb.sheets[sheet];
        clear_area(ws, area);
        let pt = &mut ws.pivots[index];
        spec.apply(pt);
        pt.location = CellRange::single(CellRef::new(new_body_row, body.col));
    }
    render(wb, sheet, index, labels)?;
    crate::slicer::settle(wb, cache_id, labels)
}

/// How to group the items of a field.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupRequest {
    /// Remove the grouping (and the grouping fields built on the field).
    None,
    /// Date parts; the finest selected part groups the field itself, coarser
    /// parts become new grouping fields placed before it.
    Dates {
        /// Group by year (adds a `Years` grouping field when finer parts are selected).
        years: bool,
        /// Group by quarter.
        quarters: bool,
        /// Group by month.
        months: bool,
        /// Group by day of the month.
        days: bool,
    },
    /// Date and time parts with optional bounds (the Grouping dialog).
    DateParts(DateGrouping),
    /// Numeric ranges; missing bounds follow the data.
    Numbers {
        /// Lower bound of the first range; `None` = minimum of the data.
        start: Option<f64>,
        /// Upper bound of the last range; `None` = maximum of the data.
        end: Option<f64>,
        /// Width of each range (must be positive).
        interval: f64,
    },
}

/// Date / time grouping of the Grouping dialog (§18.10.1.77 `rangePr` with
/// `groupBy` seconds … years, `startDate` / `endDate`, `groupInterval`).
#[derive(Debug, Clone, PartialEq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct DateGrouping {
    /// Group by year.
    pub years: bool,
    /// Group by quarter.
    pub quarters: bool,
    /// Group by month.
    pub months: bool,
    /// Group by day (of the year, or ranges of `days_interval` days).
    pub days: bool,
    /// Group by hour.
    pub hours: bool,
    /// Group by minute.
    pub minutes: bool,
    /// Group by second.
    pub seconds: bool,
    /// First date (serial); `None` = the earliest value (`autoStart`).
    pub start: Option<f64>,
    /// Last date (serial); `None` = the latest value (`autoEnd`).
    pub end: Option<f64>,
    /// Days per group when days are the only part (`groupInterval`, ≥ 1).
    pub days_interval: f64,
}

/// Remove cache fields `gone` of cache `cache_id`, re-pointing its pivot tables.
fn remove_cache_fields(wb: &mut Workbook, cache_id: u32, gone: &[u32]) -> Result<(), String> {
    if gone.is_empty() {
        return Ok(());
    }
    let cache = cache_mut(wb, cache_id)?;
    let old_len = cache.fields.len();
    let mut map: Vec<Option<u32>> = Vec::with_capacity(old_len);
    let mut next = 0u32;
    for i in 0..old_len as u32 {
        if gone.contains(&i) {
            map.push(None);
        } else {
            map.push(Some(next));
            next += 1;
        }
    }
    let mut i = 0u32;
    cache.fields.retain(|_| {
        let keep = !gone.contains(&i);
        i += 1;
        keep
    });
    for f in &mut cache.fields {
        if let Some(g) = &mut f.group {
            g.base = g.base.and_then(|b| map.get(b as usize).copied().flatten());
            g.par = g.par.and_then(|b| map.get(b as usize).copied().flatten());
        }
    }
    // Records keep one value per database field; derived fields come last.
    cache.dirty = true;
    let n_new = next as usize;
    let remap = |f: u32| map.get(f as usize).copied().flatten();
    for (s, i) in users(wb, cache_id) {
        remap_pivot(&mut wb.sheets[s].pivots[i], &remap, n_new);
    }
    Ok(())
}

/// The name of a new grouping field `base` of field `of`, not yet used by the cache: over
/// the data model it is a column of the same table (`Table[base]`).
fn group_name(cache: &PivotCache, of: u32, base: &str) -> String {
    let table = (cache.model)
        .then(|| cache.fields.get(of as usize)?.name.split_once('['))
        .flatten()
        .map(|(t, _)| t);
    let Some(table) = table else {
        return unique_name(cache, base);
    };
    // One more candidate than there are fields: one of them is free.
    (1..=cache.fields.len() + 1)
        .map(|n| match n {
            1 => format!("{table}[{base}]"),
            n => format!("{table}[{base}{n}]"),
        })
        .find(|cand| {
            let l = cand.to_lowercase();
            cache.fields.iter().all(|f| f.name.to_lowercase() != l)
        })
        .unwrap_or_default()
}

/// Field `field` of the cache is a measure of the data model.
fn is_measure(cache: &PivotCache, field: u32) -> bool {
    cache.model
        && (cache.fields.get(field as usize)).is_some_and(|f| !f.derived && f.name.starts_with('['))
}

/// A field name not yet used by the cache.
fn unique_name(cache: &PivotCache, base: &str) -> String {
    let taken = |n: &str| {
        cache
            .fields
            .iter()
            .any(|f| f.name.to_lowercase() == n.to_lowercase())
    };
    if !taken(base) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let cand = format!("{base}{n}");
        if !taken(&cand) {
            return cand;
        }
        n += 1;
    }
}

/// Group (or ungroup) the items of cache field `field` of pivot `index`
/// (§18.10.1.27 `fieldGroup`). The grouping belongs to the cache, so every
/// pivot table sharing it is re-rendered.
pub fn group_field(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    req: &GroupRequest,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let sys = date_system(wb);
    {
        let cache = cache_mut(wb, cache_id)?;
        let f = cache
            .fields
            .get(field as usize)
            .ok_or("unknown pivot field")?;
        if f.derived || f.formula.is_some() || is_measure(cache, field) {
            return Err("only a source field can be grouped".into());
        }
    }
    // Drop the grouping fields built on this field.
    let gone: Vec<u32> = {
        let cache = cache_mut(wb, cache_id)?;
        cache
            .fields
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                *i as u32 != field
                    && f.derived
                    && f.formula.is_none()
                    && f.group.as_ref().is_some_and(|g| g.base == Some(field))
            })
            .map(|(i, _)| i as u32)
            .collect()
    };
    remove_cache_fields(wb, cache_id, &gone)?;
    let cache = cache_mut(wb, cache_id)?;
    let values: Vec<CellValue> = if cache.model {
        // Items of a dimension may have no record.
        cache.fields[field as usize].items.clone()
    } else {
        cache
            .records
            .iter()
            .map(|r| r.get(field as usize).cloned().unwrap_or_default())
            .collect()
    };
    let mut added: Vec<u32> = Vec::new();
    match req {
        GroupRequest::None => {
            cache.fields[field as usize].group = None;
        }
        GroupRequest::Numbers {
            start,
            end,
            interval,
        } => {
            if interval.is_nan() || *interval <= 0.0 {
                return Err("the interval must be positive".into());
            }
            let (lo, hi, ints, blank) = group::value_bounds(values.iter(), sys)
                .ok_or("the field has non-numeric values")?;
            let r = PivotRangeGroup {
                group_by: PivotGroupBy::Range,
                auto_start: start.is_none(),
                auto_end: end.is_none(),
                start: start.unwrap_or(lo),
                end: end.unwrap_or(hi),
                interval: *interval,
                dates: false,
            };
            if r.end < r.start {
                return Err("the end is before the start".into());
            }
            let items = group::range_items(&r, ints, blank, labels, sys);
            cache.fields[field as usize].group = Some(PivotFieldGroup {
                base: Some(field),
                range: Some(r),
                items,
                ..PivotFieldGroup::default()
            });
        }
        GroupRequest::Dates { .. } | GroupRequest::DateParts(_) => {
            let g = match req {
                GroupRequest::DateParts(g) => g.clone(),
                GroupRequest::Dates {
                    years,
                    quarters,
                    months,
                    days,
                } => DateGrouping {
                    years: *years,
                    quarters: *quarters,
                    months: *months,
                    days: *days,
                    ..DateGrouping::default()
                },
                _ => DateGrouping::default(),
            };
            let parts: Vec<PivotGroupBy> = [
                (PivotGroupBy::Years, g.years),
                (PivotGroupBy::Quarters, g.quarters),
                (PivotGroupBy::Months, g.months),
                (PivotGroupBy::Days, g.days),
                (PivotGroupBy::Hours, g.hours),
                (PivotGroupBy::Minutes, g.minutes),
                (PivotGroupBy::Seconds, g.seconds),
            ]
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(p, _)| p)
            .collect();
            let Some((&finest, coarser)) = parts.split_last() else {
                return Err("choose at least one date part".into());
            };
            let (lo, hi, _, blank) = group::value_bounds(values.iter(), sys)
                .ok_or("the field has values that are not dates")?;
            let (lo, hi) = group::date_bounds(lo, hi);
            let (lo, hi) = (g.start.unwrap_or(lo), g.end.unwrap_or(hi));
            if hi < lo {
                return Err("the end is before the start".into());
            }
            // Ranges of n days only when days are the only part (as the dialog allows).
            let n_days = if parts == [PivotGroupBy::Days] {
                g.days_interval.max(1.0).floor()
            } else {
                1.0
            };
            let range = |by: PivotGroupBy| PivotRangeGroup {
                group_by: by,
                auto_start: g.start.is_none(),
                auto_end: g.end.is_none(),
                start: lo,
                end: hi,
                interval: if by == PivotGroupBy::Days {
                    n_days
                } else {
                    1.0
                },
                dates: true,
            };
            // Coarser parts: new grouping fields (§18.10.1.27 `base`), each the
            // `par` of the next finer one.
            let first_new = cache.fields.len() as u32;
            for (j, by) in coarser.iter().enumerate() {
                let name = match by {
                    PivotGroupBy::Years => &labels.years_field,
                    PivotGroupBy::Quarters => &labels.quarters_field,
                    PivotGroupBy::Days => &labels.days_field,
                    PivotGroupBy::Hours => &labels.hours_field,
                    PivotGroupBy::Minutes => &labels.minutes_field,
                    _ => &labels.months_field,
                };
                let name = group_name(cache, field, name);
                let r = range(*by);
                let items = group::range_items(&r, true, blank, labels, sys);
                let par = (j > 0).then(|| first_new + j as u32 - 1);
                cache.fields.push(PivotCacheField {
                    name,
                    derived: true,
                    group: Some(PivotFieldGroup {
                        par,
                        base: Some(field),
                        range: Some(r),
                        items,
                        ..PivotFieldGroup::default()
                    }),
                    ..PivotCacheField::default()
                });
                added.push(first_new + j as u32);
            }
            let r = range(finest);
            let items = group::range_items(&r, true, blank, labels, sys);
            cache.fields[field as usize].group = Some(PivotFieldGroup {
                par: added.last().copied(),
                base: Some(field),
                range: Some(r),
                items,
                ..PivotFieldGroup::default()
            });
        }
    }
    cache.dirty = true;
    // Selections by value no longer match the new items; new grouping fields
    // go before the field on its axis.
    let list = users(wb, cache_id);
    for (s, i) in &list {
        let pt = &mut wb.sheets[*s].pivots[*i];
        for p in &mut pt.filters {
            if p.field == field {
                p.selected.clear();
            }
        }
        if let Some(o) = pt.fields.get_mut(field as usize) {
            o.hidden.clear();
            o.collapsed.clear();
        }
        pt.field_filters
            .retain(|f| f.field != field || !f.kind.is_caption());
        for axis in [&mut pt.rows, &mut pt.cols] {
            if let Some(pos) = axis.iter().position(|f| *f == field) {
                for (j, a) in added.iter().enumerate() {
                    axis.insert(pos + j, *a);
                }
            }
        }
        pt.dirty = true;
    }
    for (s, i) in list {
        let area = occupied(&wb.sheets[s].pivots[i]);
        clear_area(&mut wb.sheets[s], area);
        render(wb, s, i, labels)?;
    }
    Ok(())
}

/// Add (`field` = `None`) or change a calculated field (§18.10.1.3
/// `cacheField/@formula`). A new field is added to the values of pivot
/// `index`. Returns the cache field index.
pub fn set_calculated_field(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: Option<u32>,
    name: &str,
    formula: &str,
    labels: &PivotLabels,
) -> Result<u32, String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("the field needs a name".into());
    }
    let cache = cache_mut(wb, cache_id)?;
    if cache
        .fields
        .iter()
        .enumerate()
        .any(|(i, f)| f.name.to_lowercase() == name.to_lowercase() && Some(i as u32) != field)
    {
        return Err("a field with this name exists".into());
    }
    calc::compile(formula, &cache.fields)?;
    let text = calc::stored(formula, &cache.fields)?;
    let fi = if let Some(f) = field {
        let fld = cache
            .fields
            .get_mut(f as usize)
            .filter(|x| x.formula.is_some())
            .ok_or("not a calculated field")?;
        fld.name = name.to_owned();
        fld.formula = Some(text);
        f
    } else {
        cache.fields.push(PivotCacheField {
            name: name.to_owned(),
            formula: Some(text),
            derived: true,
            ..PivotCacheField::default()
        });
        let f = cache.fields.len() as u32 - 1;
        let pt = &mut wb.sheets[sheet].pivots[index];
        pt.values.push(PivotDataField {
            field: f,
            ..PivotDataField::default()
        });
        f
    };
    cache_mut(wb, cache_id)?.dirty = true;
    for (s, i) in users(wb, cache_id) {
        let area = occupied(&wb.sheets[s].pivots[i]);
        clear_area(&mut wb.sheets[s], area);
        render(wb, s, i, labels)?;
    }
    Ok(fi)
}

/// Remove a calculated field from the cache (and every pivot table using it).
pub fn remove_calculated_field(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let ok = cache_mut(wb, cache_id)?
        .fields
        .get(field as usize)
        .is_some_and(|f| f.formula.is_some());
    if !ok {
        return Err("not a calculated field".into());
    }
    let areas: Vec<(usize, CellRange)> = users(wb, cache_id)
        .into_iter()
        .map(|(s, i)| (s, occupied(&wb.sheets[s].pivots[i])))
        .collect();
    for (s, a) in areas {
        clear_area(&mut wb.sheets[s], a);
    }
    remove_cache_fields(wb, cache_id, &[field])?;
    for (s, i) in users(wb, cache_id) {
        render(wb, s, i, labels)?;
    }
    Ok(())
}

/// Append the text item `name` to `items` unless an equal item exists.
fn add_item(items: &mut Vec<CellValue>, name: &str) {
    let v = CellValue::Text(name.to_owned());
    let key = PivotItemKey::of(&v);
    if !items.iter().any(|x| PivotItemKey::of(x) == key) {
        items.push(v);
    }
}

/// Re-render every pivot table using cache `cache_id`.
fn render_users(wb: &mut Workbook, cache_id: u32, labels: &PivotLabels) -> Result<(), String> {
    for (s, i) in users(wb, cache_id) {
        let area = occupied(&wb.sheets[s].pivots[i]);
        clear_area(&mut wb.sheets[s], area);
        render(wb, s, i, labels)?;
    }
    Ok(())
}

/// Add a calculated item to cache field `field` of pivot `index`, or change
/// the one currently named `old` (§18.10.1.8 `calculatedItem`). The formula
/// names other items of the field (bare or quoted: `='Hà Nội'+'Đà Nẵng'`).
#[allow(clippy::too_many_arguments)]
pub fn set_calculated_item(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    old: Option<&str>,
    name: &str,
    formula: &str,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    refuse_model(wb, cache_id)?;
    let name = name.trim();
    if name.is_empty() {
        return Err("the item needs a name".into());
    }
    let cache = cache_mut(wb, cache_id)?;
    let f = cache
        .fields
        .get(field as usize)
        .ok_or("unknown pivot field")?;
    let grouped = f
        .group
        .as_ref()
        .is_some_and(|g| g.range.is_some() || !g.discrete.is_empty());
    if f.derived || f.formula.is_some() || grouped {
        return Err("calculated items need an ungrouped source field".into());
    }
    let key = |s: &str| PivotItemKey::of(&CellValue::Text(s.to_owned()));
    let old_key = old.map(key);
    let taken = f
        .items
        .iter()
        .any(|v| PivotItemKey::of(v) == key(name) && Some(PivotItemKey::of(v)) != old_key);
    if taken {
        return Err("an item with this name exists".into());
    }
    // Validate the formula against the other items of the field.
    let others: Vec<PivotCacheField> = f
        .items
        .iter()
        .filter(|v| Some(PivotItemKey::of(v)) != old_key)
        .map(|v| PivotCacheField {
            name: value_text(v),
            ..PivotCacheField::default()
        })
        .collect();
    calc::compile(formula, &others)?;
    let text = calc::stored(formula, &others)?;
    let items = &mut cache.fields[field as usize].items;
    if let Some(o) = old {
        let ok = key(o);
        let ci = cache
            .calculated_items
            .iter_mut()
            .find(|c| c.field == field && key(&c.name) == ok)
            .ok_or("not a calculated item")?;
        ci.name = name.to_owned();
        ci.formula = text;
        if let Some(v) = items.iter_mut().find(|v| PivotItemKey::of(v) == ok) {
            *v = CellValue::Text(name.to_owned());
        }
    } else {
        add_item(items, name);
        cache.calculated_items.push(bo_model::sheet::PivotCalcItem {
            field,
            name: name.to_owned(),
            formula: text,
        });
    }
    cache.dirty = true;
    render_users(wb, cache_id, labels)
}

/// Remove the calculated item `name` of cache field `field`.
pub fn remove_calculated_item(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    name: &str,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let key = PivotItemKey::of(&CellValue::Text(name.to_owned()));
    let cache = cache_mut(wb, cache_id)?;
    let before = cache.calculated_items.len();
    cache
        .calculated_items
        .retain(|c| c.field != field || PivotItemKey::of(&CellValue::Text(c.name.clone())) != key);
    if cache.calculated_items.len() == before {
        return Err("not a calculated item".into());
    }
    if let Some(f) = cache.fields.get_mut(field as usize) {
        f.items.retain(|v| PivotItemKey::of(v) != key);
    }
    cache.dirty = true;
    render_users(wb, cache_id, labels)
}

/// The field a manual grouping of `field` works on: `(base field, existing
/// group field)` (§18.10.1.27 `fieldGroup/@base`, `discretePr`).
fn discrete_target(cache: &PivotCache, field: u32) -> Result<(u32, Option<u32>), String> {
    let f = cache
        .fields
        .get(field as usize)
        .ok_or("unknown pivot field")?;
    if let Some(g) = &f.group {
        if f.derived && !g.discrete.is_empty() {
            return Ok((g.base.ok_or("bad group field")?, Some(field)));
        }
        if g.range.is_some() || !g.discrete.is_empty() {
            return Err("the field is grouped by dates or ranges".into());
        }
    }
    if f.derived || f.formula.is_some() {
        return Err("only a source field can be grouped".into());
    }
    let existing = cache.fields.iter().position(|o| {
        o.derived
            && o.group
                .as_ref()
                .is_some_and(|g| g.base == Some(field) && !g.discrete.is_empty())
    });
    Ok((field, existing.map(|i| i as u32)))
}

/// Captions of every base item under the manual grouping `group` (or the
/// items themselves when there is none).
fn base_captions(cache: &PivotCache, base: u32, group: Option<u32>) -> Vec<CellValue> {
    let items = &cache.fields[base as usize].items;
    let g = group.and_then(|g| cache.fields.get(g as usize)?.group.as_ref());
    items
        .iter()
        .enumerate()
        .map(|(i, v)| {
            g.and_then(|g| g.items.get(*g.discrete.get(i)? as usize).cloned())
                .unwrap_or_else(|| v.clone())
        })
        .collect()
}

/// Base items selected through `field`: base items directly, or every base
/// item of the selected groups.
fn selected_base(
    cache: &PivotCache,
    field: u32,
    base: u32,
    group: Option<u32>,
    items: &[usize],
) -> Vec<usize> {
    if Some(field) == group {
        let g = group
            .and_then(|g| cache.fields.get(g as usize)?.group.as_ref())
            .map_or(&[][..], |g| g.discrete.as_slice());
        g.iter()
            .enumerate()
            .filter(|(_, x)| items.contains(&(**x as usize)))
            .map(|(i, _)| i)
            .collect()
    } else {
        let n = cache.fields[base as usize].items.len();
        items.iter().copied().filter(|i| *i < n).collect()
    }
}

/// Store the captions of the base items as the manual grouping of `base`:
/// a new grouping field (named after the base, placed before it on its axis)
/// or the existing one; it is removed when no item is grouped any more.
fn store_discrete(
    wb: &mut Workbook,
    cache_id: u32,
    base: u32,
    group: Option<u32>,
    captions: &[CellValue],
) -> Result<Option<u32>, String> {
    let cache = cache_mut(wb, cache_id)?;
    let own = cache.fields[base as usize].items.clone();
    let identity = captions
        .iter()
        .zip(&own)
        .all(|(c, o)| PivotItemKey::of(c) == PivotItemKey::of(o));
    if identity {
        if let Some(g) = group {
            if let Some(b) = cache.fields[base as usize].group.as_mut() {
                b.par = None;
            }
            if cache.fields[base as usize]
                .group
                .as_ref()
                .is_some_and(|b| *b == PivotFieldGroup::default())
            {
                cache.fields[base as usize].group = None;
            }
            remove_cache_fields(wb, cache_id, &[g])?;
        }
        return Ok(None);
    }
    // groupItems in order of first appearance, discretePr maps each base item.
    let mut items: Vec<CellValue> = Vec::new();
    let mut discrete = Vec::with_capacity(captions.len());
    for c in captions {
        let key = PivotItemKey::of(c);
        let at = items
            .iter()
            .position(|x| PivotItemKey::of(x) == key)
            .unwrap_or_else(|| {
                items.push(c.clone());
                items.len() - 1
            });
        discrete.push(at as u32);
    }
    let fg = PivotFieldGroup {
        base: Some(base),
        discrete,
        items,
        ..PivotFieldGroup::default()
    };
    if let Some(g) = group {
        {
            let par = cache.fields[g as usize].group.as_ref().and_then(|x| x.par);
            cache.fields[g as usize].group = Some(PivotFieldGroup { par, ..fg });
            Ok(Some(g))
        }
    } else {
        {
            let own = &cache.fields[base as usize].name;
            let own = match own.split_once('[') {
                Some((_, c)) if cache.model => c.strip_suffix(']').unwrap_or(c),
                _ => own,
            };
            let name = group_name(cache, base, own);
            cache.fields.push(PivotCacheField {
                name,
                derived: true,
                group: Some(fg),
                ..PivotCacheField::default()
            });
            let g = cache.fields.len() as u32 - 1;
            // §18.10.1.27 par: the base field's grouping parent.
            let b = &mut cache.fields[base as usize];
            match &mut b.group {
                Some(x) => x.par = Some(g),
                None => {
                    b.group = Some(PivotFieldGroup {
                        par: Some(g),
                        ..PivotFieldGroup::default()
                    });
                }
            }
            for (s, i) in users(wb, cache_id) {
                let pt = &mut wb.sheets[s].pivots[i];
                for axis in [&mut pt.rows, &mut pt.cols] {
                    if let Some(pos) = axis.iter().position(|f| *f == base) {
                        axis.insert(pos, g);
                    }
                }
            }
            Ok(Some(g))
        }
    }
}

/// Group the selected items of `field` (§18.10.1.26 `discretePr`): items of a
/// source field, or groups / items of its grouping field. The new group is
/// named [`PivotLabels::group`]. Returns the grouping field.
pub fn group_items(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    items: &[usize],
    labels: &PivotLabels,
) -> Result<u32, String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let cache = cache_mut(wb, cache_id)?;
    if is_measure(cache, field) {
        return Err("only a source field can be grouped".into());
    }
    if cache.calculated_items.iter().any(|c| c.field == field) {
        return Err("a field with calculated items cannot be grouped".into());
    }
    let (base, group) = discrete_target(cache, field)?;
    let sel = selected_base(cache, field, base, group, items);
    if sel.is_empty() {
        return Err("select the items to group".into());
    }
    let mut captions = base_captions(cache, base, group);
    let taken: Vec<PivotItemKey> = captions
        .iter()
        .chain(&cache.fields[base as usize].items)
        .map(PivotItemKey::of)
        .collect();
    let mut n = 1;
    let caption = loop {
        let c = CellValue::Text(labels.group.replace("{n}", &n.to_string()));
        if !taken.contains(&PivotItemKey::of(&c)) {
            break c;
        }
        n += 1;
    };
    for i in sel {
        captions[i] = caption.clone();
    }
    let g = store_discrete(wb, cache_id, base, group, &captions)?.ok_or("nothing to group")?;
    cache_mut(wb, cache_id)?.dirty = true;
    render_users(wb, cache_id, labels)?;
    Ok(g)
}

/// Ungroup the selected groups (or items) of `field`: their base items show
/// as themselves again; the grouping field goes away with the last group.
pub fn ungroup_items(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    items: &[usize],
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let cache = cache_mut(wb, cache_id)?;
    let (base, group) = discrete_target(cache, field)?;
    if group.is_none() {
        return Err("the field has no groups".into());
    }
    let sel = selected_base(cache, field, base, group, items);
    let own = cache.fields[base as usize].items.clone();
    let mut captions = base_captions(cache, base, group);
    for i in sel {
        captions[i] = own[i].clone();
    }
    store_discrete(wb, cache_id, base, group, &captions)?;
    cache_mut(wb, cache_id)?.dirty = true;
    render_users(wb, cache_id, labels)
}

/// The relationships part name of a part (OPC §9.3).
fn rels_name(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// Delete pivot `index` of `sheet`: its cells, its part (when read from a
/// file) and its cache when no other pivot table uses it.
pub fn delete_pivot(wb: &mut Workbook, sheet: usize, index: usize) -> Result<(), String> {
    let pt = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .cloned()
        .ok_or("no such pivot table")?;
    let sheet_name = wb.sheets[sheet].name.clone();
    retarget_pivot_charts(wb, &sheet_name, &pt.name, None);
    let ws = &mut wb.sheets[sheet];
    clear_area(ws, occupied(&pt));
    ws.pivots.remove(index);
    if !pt.part.is_empty() {
        ws.rels.retain(|r| r.target != pt.part);
        let rels = rels_name(&pt.part);
        wb.opaque
            .parts
            .retain(|p| p.name != pt.part && p.name != rels);
    }
    if users(wb, pt.cache_id).is_empty() {
        crate::datamodel::pivot::forget_cache(wb, pt.cache_id);
        if let Some(ci) = wb
            .pivot_caches
            .iter()
            .position(|c| c.cache_id == pt.cache_id)
        {
            let c = wb.pivot_caches.remove(ci);
            if !c.part.is_empty() {
                wb.opaque.workbook_rels.retain(|r| r.id != c.rel_id);
                let rels = rels_name(&c.part);
                wb.opaque.parts.retain(|p| {
                    p.name != c.part && p.name != rels && Some(&p.name) != c.records_part.as_ref()
                });
            }
        }
    }
    Ok(())
}

/// Move pivot `index` of `sheet` so that its top-left (report filters
/// included) is `dest` of `dest_sheet`. Returns its new index.
pub fn move_pivot(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    dest_sheet: usize,
    dest: CellRef,
    labels: &PivotLabels,
) -> Result<usize, String> {
    let pt = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .cloned()
        .ok_or("no such pivot table")?;
    if dest_sheet >= wb.sheets.len() {
        return Err("no such sheet".into());
    }
    let cache = wb
        .pivot_caches
        .iter()
        .find(|c| c.cache_id == pt.cache_id)
        .ok_or("pivot cache missing")?;
    if let Some((si, r)) = cache_source(wb, cache) {
        if si == dest_sheet && r.contains(dest) {
            return Err("the pivot table would overlap its source".into());
        }
    }
    let area = occupied(&pt);
    clear_area(&mut wb.sheets[sheet], area);
    let mut moved = wb.sheets[sheet].pivots.remove(index);
    let p = moved.filters.len() as u32;
    let body = CellRef::new(dest.row + if p > 0 { p + 1 } else { 0 }, dest.col);
    moved.location = CellRange::single(body);
    moved.dirty = true;
    // A pivot table read from a file keeps its part; its relationship follows it.
    if dest_sheet != sheet && !moved.part.is_empty() {
        if let Some(pos) = wb.sheets[sheet]
            .rels
            .iter()
            .position(|r| r.target == moved.part)
        {
            let mut rel = wb.sheets[sheet].rels.remove(pos);
            let ids: HashSet<String> = wb.sheets[dest_sheet]
                .rels
                .iter()
                .map(|r| r.id.clone())
                .collect();
            let mut n = 1;
            while ids.contains(&format!("rIdPivot{n}")) {
                n += 1;
            }
            rel.id = format!("rIdPivot{n}");
            wb.sheets[dest_sheet].rels.push(rel);
        }
    }
    if dest_sheet != sheet {
        let (from, to) = (
            wb.sheets[sheet].name.clone(),
            wb.sheets[dest_sheet].name.clone(),
        );
        retarget_pivot_charts(wb, &from, &moved.name, Some(&to));
    }
    let ws = &mut wb.sheets[dest_sheet];
    ws.pivots.push(moved);
    let at = ws.pivots.len() - 1;
    render(wb, dest_sheet, at, labels)?;
    Ok(at)
}

/// Point the cache of pivot `index` at a new source range and refresh it.
pub fn change_source(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    src_sheet: usize,
    range: CellRange,
    labels: &PivotLabels,
) -> Result<(), String> {
    let cache_id = wb
        .sheets
        .get(sheet)
        .and_then(|s| s.pivots.get(index))
        .map(|p| p.cache_id)
        .ok_or("no such pivot table")?;
    let name = wb
        .sheets
        .get(src_sheet)
        .ok_or("no such sheet")?
        .name
        .clone();
    if range.rows() < 2 {
        return Err("empty source".into());
    }
    refuse_model(wb, cache_id)?;
    for (s, i) in users(wb, cache_id) {
        let p = &wb.sheets[s].pivots[i];
        if s == src_sheet && overlaps(occupied(p), range) {
            return Err("the pivot table would overlap its source".into());
        }
    }
    let cache = cache_mut(wb, cache_id)?;
    cache.source_sheet = Some(name);
    cache.source_ref = Some(range.to_string());
    cache.source_name = None;
    for (s, i) in users(wb, cache_id) {
        let area = occupied(&wb.sheets[s].pivots[i]);
        clear_area(&mut wb.sheets[s], area);
    }
    refresh_cache(wb, cache_id, labels, None)
}

fn overlaps(a: CellRange, b: CellRange) -> bool {
    a.first.row <= b.last.row
        && b.first.row <= a.last.row
        && a.first.col <= b.last.col
        && b.first.col <= a.last.col
}

/// Remove every cell of `area`.
fn clear_area(ws: &mut Worksheet, area: CellRange) {
    let keys: Vec<(u32, u32)> = ws
        .cells
        .range((area.first.row, 0)..=(area.last.row, MAX_COLS))
        .map(|(k, _)| *k)
        .filter(|(_, c)| *c >= area.first.col && *c <= area.last.col)
        .collect();
    for k in keys {
        ws.cells.remove(&k);
    }
}

/// The pivot table whose body or report filters contain a cell.
pub fn pivot_at(ws: &Worksheet, row: u32, col: u32) -> Option<usize> {
    ws.pivots
        .iter()
        .position(|p| occupied(p).contains(CellRef::new(row, col)))
}

#[cfg(test)]
mod tests;
