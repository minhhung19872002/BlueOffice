//! Pivot tables over the data model.
//!
//! The cache of such a pivot table has one field per model column (`Table[Column]`, every
//! table in model order, calculated columns included) and one per measure (`[Measure]`). Its
//! records are rebuilt on every render: the rows of a **base table** — the table from which
//! every table the report uses is reached through active many-to-one relationships (a fact
//! table) — joined with the rows they relate to. Row, column and filter fields are therefore
//! ordinary cache fields for the pivot engine (subtotals, layouts, sorting, styles), plain
//! value fields aggregate the joined records, and a value field over a measure takes the
//! measure evaluated in the filter context of each report cell
//! ([`crate::pivot::compute::MeasureSource`]).
//!
//! The records are written as an ordinary pivot cache (§18.10.1.67–68, without
//! `refreshOnLoad`), so other software shows the report's values.

use super::eval::{blank_without_rows, Context, Evaluator, Tuples};
use super::{DataModel, Key, ModelData};
use crate::pivot::compute::{CellContext, FieldFilter, MeasureSource};
use crate::pivot::{PivotLabels, PivotSpec};
use bo_model::sheet::{
    CellRange, CellRef, CellValue, PivotCache, PivotCacheField, PivotTable, SlicerSource, Workbook,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What a cache field of a model pivot table is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Column `1` of table `0`.
    Column(usize, usize),
    /// Measure (index in the definitions).
    Measure(usize),
}

/// Field names and kinds of a model pivot cache.
#[must_use]
pub fn field_list(md: &ModelData) -> Vec<(String, FieldKind)> {
    let mut out = Vec::new();
    for (t, td) in md.tables.iter().enumerate() {
        for (c, name) in td.columns.iter().enumerate() {
            out.push((format!("{}[{}]", td.name, name), FieldKind::Column(t, c)));
        }
    }
    for (mi, m) in md.def.measures.iter().enumerate() {
        out.push((format!("[{}]", m.name), FieldKind::Measure(mi)));
    }
    out
}

/// Cache `cache_id` is built from the data model.
#[must_use]
pub fn is_model_cache(wb: &Workbook, cache_id: u32) -> bool {
    super::defs_part(wb).is_some() && DataModel::read(wb).pivots.contains(&cache_id)
}

/// Forget cache `cache_id` (its last pivot table was deleted).
pub fn forget_cache(wb: &mut Workbook, cache_id: u32) {
    if super::defs_part(wb).is_none() {
        return;
    }
    let mut dm = DataModel::read(wb);
    if dm.pivots.contains(&cache_id) {
        dm.pivots.retain(|p| *p != cache_id);
        dm.write(wb);
    }
}

/// The loaded model of a pivot table and the kind of every cache field.
pub struct ModelPivot {
    /// Loaded model.
    pub md: ModelData,
    /// Kind of every cache field of the model (grouping and calculated fields follow them).
    pub kinds: Vec<FieldKind>,
    /// The table whose rows are the records of the cache.
    pub base: usize,
    /// Filters of the slicers of model tables.
    outer: Vec<FieldFilter>,
}

impl MeasureSource for ModelPivot {
    fn is_measure(&self, field: u32) -> bool {
        matches!(self.kinds.get(field as usize), Some(FieldKind::Measure(_)))
    }

    fn measure(&self, field: u32, ctx: &CellContext) -> CellValue {
        let Some(FieldKind::Measure(mi)) = self.kinds.get(field as usize) else {
            return CellValue::Empty;
        };
        let ctx = self.context(ctx);
        Evaluator::new(&self.md).measure(*mi, &ctx).into_cell()
    }

    fn needs_records(&self, field: u32) -> bool {
        match self.kinds.get(field as usize) {
            Some(FieldKind::Measure(mi)) => blank_without_rows(&self.md, *mi, self.base),
            _ => true,
        }
    }

    fn outer_filters(&self) -> &[FieldFilter] {
        &self.outer
    }

    fn combinations(
        &self,
        fields: &[u32],
        ctx: &CellContext,
        max: usize,
    ) -> Option<Vec<Vec<CellValue>>> {
        let mut columns = Vec::with_capacity(fields.len());
        for f in fields {
            match self.kinds.get(*f as usize) {
                Some(FieldKind::Column(t, c)) => columns.push((*t, *c)),
                _ => return Some(Vec::new()),
            }
        }
        let mut left: Vec<usize> = columns.iter().map(|(t, _)| *t).collect();
        left.sort_unstable();
        left.dedup();
        if left.iter().all(|t| *t == self.base) {
            return Some(Vec::new());
        }
        let ctx = self.context(ctx);
        let ev = Evaluator::new(&self.md);
        let mut out: Vec<Vec<CellValue>> = vec![vec![CellValue::Empty; fields.len()]];
        while !left.is_empty() {
            // The table that relates to most of the others; the base table stands alone (its
            // rows are the records already).
            let reach_of = |t: usize| {
                let mut reach = self.md.reachable(t, &[]);
                reach.retain(|(u, _)| left.contains(u) && (t != self.base || *u == t));
                reach
            };
            let (root, reach) = (left.iter())
                .map(|t| (*t, reach_of(*t)))
                .max_by_key(|(t, r)| (r.len(), std::cmp::Reverse(*t)))?;
            left.retain(|t| !reach.iter().any(|(u, _)| u == t));
            let part: Vec<(usize, usize, usize, &Vec<usize>)> = (columns.iter().enumerate())
                .filter_map(|(i, (t, c))| {
                    let (_, path) = reach.iter().find(|(u, _)| u == t)?;
                    Some((i, *t, *c, path))
                })
                .collect();
            let visible = ev.visible(root, &ctx);
            let mut seen: HashSet<Vec<Key>> = HashSet::new();
            let mut rows: Vec<Vec<CellValue>> = Vec::new();
            for r in 0..self.md.tables[root].rows.len() {
                if visible.as_ref().is_some_and(|v| !v[r]) {
                    continue;
                }
                let values: Vec<CellValue> = (part.iter())
                    .map(|(_, t, c, path)| {
                        (self.md.follow(r as u32, path))
                            .and_then(|x| self.md.tables[*t].rows.get(x as usize)?.get(*c))
                            .cloned()
                            .unwrap_or_default()
                    })
                    .collect();
                if seen.insert(values.iter().map(Key::of).collect()) {
                    rows.push(values);
                }
            }
            if out.len().saturating_mul(rows.len()) > max {
                return None;
            }
            out = (out.iter())
                .flat_map(|have| {
                    rows.iter().map(|values| {
                        let mut t = have.clone();
                        for ((i, ..), v) in part.iter().zip(values) {
                            t[*i].clone_from(v);
                        }
                        t
                    })
                })
                .collect();
        }
        Some(out)
    }
}

impl ModelPivot {
    /// The filter context of report constraints on cache fields.
    #[must_use]
    pub(crate) fn context(&self, cell: &CellContext) -> Context {
        let mut ctx = Context::default();
        for f in &cell.filters {
            if let Some(FieldKind::Column(t, c)) = self.kinds.get(f.field as usize) {
                if f.exclude {
                    ctx.drop_values(*t, *c, &f.values);
                } else {
                    ctx.keep(*t, *c, &f.values);
                }
            }
        }
        for x in &cell.tuples {
            let cols: Option<Vec<_>> = (x.fields.iter())
                .map(|(f, codes)| match self.kinds.get(*f as usize) {
                    Some(FieldKind::Column(t, c)) => Some((*t, *c, Rc::clone(codes))),
                    _ => None,
                })
                .collect();
            if let Some(cols) = cols {
                ctx.tuples.push(Tuples {
                    cols,
                    keep: Rc::clone(&x.keep),
                });
            }
        }
        ctx
    }

    /// Take the filters of the slicers of model tables: they filter the report like hidden
    /// items of their columns.
    pub fn read_slicers(&mut self, wb: &Workbook, labels: &PivotLabels) {
        let locale = labels.locale.unwrap_or_default();
        for ws in &wb.sheets {
            for sl in &ws.slicers {
                let SlicerSource::Table {
                    table_id,
                    column,
                    shown: Some(shown),
                } = &sl.source
                else {
                    continue;
                };
                let Some((si, ti)) = wb.sheets.iter().enumerate().find_map(|(si, s)| {
                    s.tables
                        .iter()
                        .position(|t| t.id == *table_id)
                        .map(|ti| (si, ti))
                }) else {
                    continue;
                };
                let st = &wb.sheets[si].tables[ti];
                let Some(t) = self.md.table(&st.name) else {
                    continue;
                };
                let Some(ci) = st.columns.iter().position(|c| c.id == *column) else {
                    continue;
                };
                let Some(c) = self.md.tables[t].column(&st.columns[ci].name) else {
                    continue;
                };
                let Some(field) = self
                    .kinds
                    .iter()
                    .position(|k| *k == FieldKind::Column(t, c))
                else {
                    continue;
                };
                // Keys of the values whose shown text the slicer keeps.
                let header = st.header_row_count.unwrap_or(1);
                let totals = st.totals_row_count.unwrap_or(0);
                let col = st.range.first.col + ci as u32;
                let mut keep: HashSet<super::Key> = HashSet::new();
                let last = st.range.last.row.saturating_sub(totals);
                for r in st.range.first.row + header..=last {
                    let cell = wb.sheets[si].cells.get(&(r, col));
                    let text = cell
                        .map(|c| crate::render::format_cell(wb, c, &locale).text)
                        .unwrap_or_default();
                    if shown.contains(&text) {
                        keep.insert(cell.map_or(super::Key::Empty, |c| super::Key::of(&c.value)));
                    }
                }
                let Some(items) = self.items_of(field) else {
                    continue;
                };
                self.outer.push(FieldFilter {
                    field: field as u32,
                    values: (items.into_iter())
                        .filter(|v| !keep.contains(&super::Key::of(v)))
                        .collect(),
                    exclude: true,
                });
            }
        }
    }

    /// Items of a cache field: the distinct values of its column.
    fn items_of(&self, field: usize) -> Option<Vec<CellValue>> {
        match self.kinds.get(field)? {
            FieldKind::Column(t, c) => {
                let mut items = crate::pivot::distinct_items(&self.md.tables[*t].rows, *c);
                if !items.iter().any(|v| matches!(v, CellValue::Empty)) {
                    items.push(CellValue::Empty);
                }
                Some(items)
            }
            FieldKind::Measure(_) => None,
        }
    }
}

/// Tables a measure reads (directly or through the measures it names).
fn measure_tables(md: &ModelData, mi: usize, out: &mut HashSet<usize>, seen: &mut HashSet<usize>) {
    if !seen.insert(mi) {
        return;
    }
    if let Some(Ok(e)) = md.measures.get(mi) {
        for t in e.tables() {
            if let Some(x) = md.table(t) {
                out.insert(x);
            }
        }
        for b in e.brackets() {
            if let Some(x) = md.def.measure(b) {
                measure_tables(md, x, out, seen);
            }
        }
    }
    if let Some(x) = md.def.measures.get(mi).and_then(|m| md.table(&m.table)) {
        if out.is_empty() {
            out.insert(x);
        }
    }
}

/// The base table of a report using `used` tables: the one reaching most of them through
/// active relationships, then a used table, then the one with most rows.
#[must_use]
pub fn base_table<S: std::hash::BuildHasher>(md: &ModelData, used: &HashSet<usize, S>) -> usize {
    let mut best = (0usize, false, 0usize, usize::MAX);
    for t in 0..md.tables.len() {
        let reach: HashSet<usize> = md.reachable(t, &[]).into_iter().map(|(u, _)| u).collect();
        let score = (
            used.iter().filter(|u| reach.contains(u)).count(),
            used.contains(&t),
            md.tables[t].rows.len(),
            usize::MAX - t,
        );
        if best.3 == usize::MAX || score > best {
            best = score;
        }
    }
    usize::MAX - best.3
}

/// Records of the base table joined with the rows it relates to (one value per field).
#[must_use]
pub fn join(md: &ModelData, base: usize, kinds: &[FieldKind]) -> Vec<Vec<CellValue>> {
    let Some(bt) = md.tables.get(base) else {
        return Vec::new();
    };
    let reach = md.reachable(base, &[]);
    // Row of every reached table for every base row.
    let maps: Vec<(usize, Vec<Option<u32>>)> = reach
        .iter()
        .map(|(u, path)| {
            let m = (0..bt.rows.len())
                .map(|r| {
                    let mut cur = Some(r as u32);
                    for ri in path {
                        cur = cur.and_then(|x| {
                            md.rels[*ri]
                                .as_ref()
                                .and_then(|rel| rel.map.get(x as usize).copied().flatten())
                        });
                    }
                    cur
                })
                .collect();
            (*u, m)
        })
        .collect();
    let cols: Vec<(usize, usize, usize)> = kinds
        .iter()
        .enumerate()
        .filter_map(|(fi, k)| match k {
            FieldKind::Column(t, c) => {
                let mi = maps.iter().position(|(u, _)| u == t)?;
                Some((fi, mi, *c))
            }
            FieldKind::Measure(_) => None,
        })
        .collect();
    (0..bt.rows.len())
        .map(|r| {
            let mut rec = vec![CellValue::Empty; kinds.len()];
            for &(fi, mi, c) in &cols {
                let (u, map) = &maps[mi];
                if let Some(x) = map[r] {
                    if let Some(v) = md.tables[*u]
                        .rows
                        .get(x as usize)
                        .and_then(|row| row.get(c))
                    {
                        rec[fi].clone_from(v);
                    }
                }
            }
            rec
        })
        .collect()
}

/// Fields of a pivot table's areas (and hidden items).
fn used_fields(pt: &PivotTable) -> Vec<u32> {
    let mut out: Vec<u32> = pt.rows.iter().chain(&pt.cols).copied().collect();
    out.extend(pt.values.iter().map(|d| d.field));
    out.extend(pt.filters.iter().map(|f| f.field));
    out.extend(pt.field_filters.iter().map(|f| f.field));
    out.extend(
        pt.fields
            .iter()
            .enumerate()
            .filter(|(_, o)| !o.hidden.is_empty())
            .map(|(i, _)| i as u32),
    );
    out
}

/// Rebuild cache `cache_id` from the model for the pivot tables using it: fields (pivot
/// tables are re-pointed by field name when the model changed), base table, records,
/// items and number formats. Returns the loaded model.
///
/// # Errors
/// The cache is missing or the model has no tables.
pub fn sync(wb: &mut Workbook, cache_id: u32, labels: &PivotLabels) -> Result<ModelPivot, String> {
    let md = ModelData::load(wb);
    if md.tables.is_empty() {
        return Err("the data model has no tables".into());
    }
    let list = field_list(&md);
    let names: Vec<String> = list.iter().map(|(n, _)| n.clone()).collect();
    let kinds: Vec<FieldKind> = list.iter().map(|(_, k)| *k).collect();
    let ci = wb
        .pivot_caches
        .iter()
        .position(|c| c.cache_id == cache_id)
        .ok_or("pivot cache missing")?;
    // Slicers index the items of their field: their choices are kept by value.
    let slicers = crate::slicer::choices(wb, cache_id);
    let old: Vec<PivotCacheField> = std::mem::take(&mut wb.pivot_caches[ci].fields);
    let users = crate::pivot::users(wb, cache_id);
    let (map, mut derived) = carry_fields(&old, &names);
    let total = names.len() + derived.len();
    if !old.is_empty() && map != (0..total as u32).map(Some).collect::<Vec<_>>() {
        let remap = |f: u32| map.get(f as usize).copied().flatten();
        for (s, i) in &users {
            crate::pivot::remap_pivot(&mut wb.sheets[*s].pivots[*i], &remap, total);
        }
    }
    // The model columns and measures behind a grouping or calculated field.
    let named: Vec<PivotCacheField> = (names.iter())
        .map(|n| PivotCacheField {
            name: n.clone(),
            ..PivotCacheField::default()
        })
        .collect();
    let sources = |f: u32| -> Vec<u32> {
        let Some(d) = (f as usize)
            .checked_sub(names.len())
            .and_then(|i| derived.get(i))
        else {
            return vec![f];
        };
        match (&d.formula, &d.group) {
            (Some(formula), _) => crate::pivot::formula_fields(formula, &named),
            (None, Some(g)) => g.base.into_iter().collect(),
            _ => Vec::new(),
        }
    };
    // Tables the reports use.
    let mut used: HashSet<usize> = HashSet::new();
    let mut seen = HashSet::new();
    for (s, i) in &users {
        let fields = used_fields(&wb.sheets[*s].pivots[*i]);
        for f in fields.into_iter().flat_map(&sources) {
            match kinds.get(f as usize) {
                Some(FieldKind::Column(t, _)) => {
                    used.insert(*t);
                }
                Some(FieldKind::Measure(mi)) => measure_tables(&md, *mi, &mut used, &mut seen),
                None => {}
            }
        }
    }
    let base = base_table(&md, &used);
    let records = join(&md, base, &kinds);
    let reached: HashSet<usize> = md
        .reachable(base, &[])
        .into_iter()
        .map(|(u, _)| u)
        .collect();
    let mut fields = Vec::with_capacity(kinds.len());
    for (fi, (name, kind)) in list.iter().enumerate() {
        let (items, fmt) = match kind {
            FieldKind::Column(t, c) => {
                let mut items = crate::pivot::distinct_items(&md.tables[*t].rows, *c);
                let blank = reached.contains(t)
                    && records.iter().any(|r| matches!(r[fi], CellValue::Empty));
                if blank && !items.iter().any(|v| matches!(v, CellValue::Empty)) {
                    items.push(CellValue::Empty);
                }
                (items, md.tables[*t].formats.get(*c).copied().unwrap_or(0))
            }
            FieldKind::Measure(mi) => {
                let fmt = md.def.measures[*mi]
                    .format
                    .as_deref()
                    .map(str::trim)
                    .filter(|f| !f.is_empty())
                    .map_or(0, |code| crate::style::num_fmt_id(&mut wb.styles, code));
                (Vec::new(), fmt)
            }
        };
        fields.push(PivotCacheField {
            name: name.clone(),
            items,
            num_fmt_id: fmt,
            ..PivotCacheField::default()
        });
    }
    // Groups of the model columns, then the grouping and calculated fields.
    for (oi, of) in old.iter().enumerate().filter(|(_, f)| !f.derived) {
        if let (Some(ni), Some(g)) = (map[oi], &of.group) {
            fields[ni as usize].group = carry_group(g, &map);
        }
    }
    fields.append(&mut derived);
    crate::pivot::regroup_items(&mut fields, &old, labels, crate::pivot::date_system(wb));
    let base_name = md.tables[base].name.clone();
    let cache = &mut wb.pivot_caches[ci];
    cache.fields = fields;
    cache.records = records.into();
    cache.dirty = true;
    cache.model = true;
    cache.source_name = Some(base_name);
    cache.source_sheet = None;
    cache.source_ref = None;
    cache.calculated_items.clear();
    crate::slicer::restore_choices(wb, cache_id, slicers);
    // Value fields over a measure are captioned with the measure's name.
    for (s, i) in &users {
        let pt = &mut wb.sheets[*s].pivots[*i];
        for d in &mut pt.values {
            if let (None, Some(FieldKind::Measure(mi))) = (&d.name, kinds.get(d.field as usize)) {
                d.name = Some(md.def.measures[*mi].name.clone());
            }
        }
    }
    let mut out = ModelPivot {
        md,
        kinds,
        base,
        outer: Vec::new(),
    };
    out.read_slicers(wb, labels);
    Ok(out)
}

/// The grouping `g` with the fields it names re-pointed (`map`: old → new); `None` when its
/// base column is gone.
fn carry_group(
    g: &bo_model::sheet::PivotFieldGroup,
    map: &[Option<u32>],
) -> Option<bo_model::sheet::PivotFieldGroup> {
    let at = |f: u32| map.get(f as usize).copied().flatten();
    let mut g = g.clone();
    if let Some(b) = g.base {
        g.base = Some(at(b)?);
    }
    g.par = g.par.and_then(at);
    Some(g)
}

/// Where the fields `old` of a model cache go when its columns and measures become `names`
/// (matched by name), and the grouping and calculated fields that follow them. Grouping
/// fields go with their column.
fn carry_fields(
    old: &[PivotCacheField],
    names: &[String],
) -> (Vec<Option<u32>>, Vec<PivotCacheField>) {
    let index: HashMap<String, u32> = (names.iter().enumerate())
        .map(|(i, n)| (n.to_lowercase(), i as u32))
        .collect();
    let mut map: Vec<Option<u32>> = (old.iter())
        .map(|f| (!f.derived).then(|| index.get(&f.name.to_lowercase()).copied())?)
        .collect();
    let mut next = names.len() as u32;
    for (i, f) in old.iter().enumerate().filter(|(_, f)| f.derived) {
        let base = f.group.as_ref().and_then(|g| g.base);
        let stays = f.formula.is_some()
            || base.is_some_and(|b| map.get(b as usize).copied().flatten().is_some());
        if stays {
            map[i] = Some(next);
            next += 1;
        }
    }
    let mut taken: HashSet<String> = index.into_keys().collect();
    let derived = (old.iter().enumerate())
        .filter(|(i, f)| f.derived && map[*i].is_some())
        .map(|(_, f)| {
            // A new column of the model may have taken the name.
            let mut name = f.name.clone();
            let mut n = 2;
            while !taken.insert(name.to_lowercase()) {
                name = match f.name.strip_suffix(']') {
                    Some(stem) => format!("{stem}{n}]"),
                    None => format!("{}{n}", f.name),
                };
                n += 1;
            }
            PivotCacheField {
                name,
                items: Vec::new(),
                group: f.group.as_ref().and_then(|g| carry_group(g, &map)),
                ..f.clone()
            }
        })
        .collect();
    (map, derived)
}

/// Create a pivot table over the data model with its top-left at `dest` of `dest_sheet`
/// (empty areas). Returns its index on the sheet.
///
/// # Errors
/// No such sheet, or the model has no tables.
pub fn create_model_pivot(
    wb: &mut Workbook,
    dest_sheet: usize,
    dest: CellRef,
    spec: &PivotSpec,
    labels: &PivotLabels,
) -> Result<usize, String> {
    if dest_sheet >= wb.sheets.len() {
        return Err("no such sheet".into());
    }
    let mut dm = DataModel::read(wb);
    if dm.tables.is_empty() {
        return Err("the data model has no tables".into());
    }
    let before = dm.clone();
    let cache_id = wb
        .pivot_caches
        .iter()
        .map(|c| c.cache_id + 1)
        .max()
        .unwrap_or(1)
        .max(1);
    wb.pivot_caches.push(PivotCache {
        cache_id,
        dirty: true,
        model: true,
        ..PivotCache::default()
    });
    dm.pivots.push(cache_id);
    dm.write(wb);
    let name = crate::pivot::new_pivot_name(wb, labels);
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
        pt.style = Some(crate::pivot::default_style());
    }
    let p = spec.filters.len() as u32;
    if p > 0 {
        pt.location = CellRange::single(CellRef::new(dest.row + p + 1, dest.col));
    }
    wb.sheets[dest_sheet].pivots.push(pt);
    let index = wb.sheets[dest_sheet].pivots.len() - 1;
    if let Err(e) = crate::pivot::render_pivot(wb, dest_sheet, index, labels) {
        wb.sheets[dest_sheet].pivots.pop();
        wb.pivot_caches.retain(|c| c.cache_id != cache_id);
        before.write(wb);
        return Err(e);
    }
    Ok(index)
}

/// Re-render every pivot table over the data model (after the model changed).
///
/// # Errors
/// A report that cannot be rendered.
pub fn render_all(wb: &mut Workbook, labels: &PivotLabels) -> Result<usize, String> {
    if super::defs_part(wb).is_none() {
        return Ok(0);
    }
    let ids = DataModel::read(wb).pivots;
    let mut n = 0;
    for id in ids {
        for (s, i) in crate::pivot::users(wb, id) {
            crate::pivot::render_pivot(wb, s, i, labels)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Re-render the model pivot tables when table `name` is in the model (a table slicer
/// changed its filter).
///
/// # Errors
/// A report that cannot be rendered.
pub fn render_for_table(wb: &mut Workbook, name: &str, labels: &PivotLabels) -> Result<(), String> {
    if super::defs_part(wb).is_none() || DataModel::read(wb).table(name).is_none() {
        return Ok(());
    }
    render_all(wb, labels).map(|_| ())
}
