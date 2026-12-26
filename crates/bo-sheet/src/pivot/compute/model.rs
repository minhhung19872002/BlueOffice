//! Reports over the workbook data model (`docs/spec-notes/sheet-datamodel.md`): the filter
//! context of every report cell for the measures, and the items of dimension tables that no
//! record of the base table uses.
//!
//! * A cell's context is the report filters, the hidden items and the date filters as filters
//!   on model columns — group captions are turned back into the values they hold — plus the
//!   cell's own items, plus the combinations of items the label / value / top-N filters left
//!   visible (subtotals and grand totals only total visible items).
//! * Records are the rows of the base table, so a dimension item without any would never show.
//!   Such items become **virtual paths**: keys of one axis without a record behind them. They
//!   show when a measure has a value for them, or when their field shows items without data.

use super::{date_matches, group, Acc, Axis, CellKey, Engine, Measure, Path};
use crate::datamodel::Key;
use bo_model::sheet::{CellValue, PivotFieldFilter};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Combinations of dimension items looked at for one report axis.
const MAX_TUPLES: usize = 100_000;
/// Report cells without records whose measures are evaluated.
const MAX_EMPTY_CELLS: usize = 50_000;

/// A constraint on one model column, handed to a [`MeasureSource`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldFilter {
    /// Cache field (a column of the model, never a grouping field).
    pub field: u32,
    /// Values kept (or dropped, `exclude`).
    pub values: Vec<CellValue>,
    /// Drop `values` instead of keeping them.
    pub exclude: bool,
}

/// Combinations of items left visible by the filters of an axis level.
#[derive(Debug, Clone)]
pub(crate) struct ItemTuples {
    /// Cache field (a column of the model) and the item every value belongs to.
    pub fields: Vec<(u32, Rc<HashMap<Key, u32>>)>,
    /// Item combinations kept.
    pub keep: Rc<HashSet<Vec<u32>>>,
}

/// The filters of one report cell.
#[derive(Debug, Clone, Default)]
pub(crate) struct CellContext {
    /// Filters on columns.
    pub filters: Vec<FieldFilter>,
    /// Filters on combinations of items.
    pub tuples: Vec<ItemTuples>,
}

/// Values of data model measures (`datamodel::pivot`): a data field over a measure
/// field takes, in every report cell, the measure evaluated in the cell's filters.
pub(crate) trait MeasureSource {
    /// Cache field `field` is a measure.
    fn is_measure(&self, field: u32) -> bool;
    /// Value of measure field `field` in `ctx`.
    fn measure(&self, field: u32, ctx: &CellContext) -> CellValue;
    /// Measure field `field` is blank wherever no row of the base table is visible (`false`
    /// when that is not certain).
    fn needs_records(&self, field: u32) -> bool;
    /// Filters on model columns from outside the pivot table (slicers of model tables).
    fn outer_filters(&self) -> &[FieldFilter];
    /// Combinations of the values of columns `fields` in their own tables under `ctx`:
    /// columns of tables that relate go together, the others are crossed. None when every
    /// field is in the base table (its records have them all). `None`: more than `max`.
    fn combinations(
        &self,
        fields: &[u32],
        ctx: &CellContext,
        max: usize,
    ) -> Option<Vec<Vec<CellValue>>>;
}

/// Item combinations left visible on `axis` by the filters of the field at `level`.
pub(super) struct Kept {
    axis: Axis,
    level: usize,
    tuples: ItemTuples,
}

impl Engine<'_> {
    /// The model column behind field `f` (the base field of a group).
    fn column_of(&self, f: u32) -> u32 {
        self.cache.fields[f as usize]
            .group
            .as_ref()
            .filter(|_| self.grouped(f))
            .and_then(|g| g.base)
            .unwrap_or(f)
    }

    /// The items `values` of field `f` as a filter on its model column.
    fn column_filter(&self, f: u32, values: &[CellValue], exclude: bool) -> FieldFilter {
        let field = self.column_of(f);
        if !self.grouped(f) {
            return FieldFilter {
                field,
                values: values.to_vec(),
                exclude,
            };
        }
        let wanted: HashSet<Key> = values.iter().map(Key::of).collect();
        let hit: Vec<bool> = (self.items(f).iter())
            .map(|v| wanted.contains(&Key::of(v)))
            .collect();
        FieldFilter {
            field,
            values: (self.cache.fields[field as usize].items.iter())
                .filter(|v| {
                    hit.get(self.item_of(f, v) as usize)
                        .copied()
                        .unwrap_or(false)
                })
                .cloned()
                .collect(),
            exclude,
        }
    }

    /// The filters every cell of the report has.
    fn report_context(&self) -> CellContext {
        let mut out = CellContext::default();
        for f in &self.spec.filters {
            if !f.selected.is_empty() {
                out.filters
                    .push(self.column_filter(f.field, &f.selected, false));
            }
        }
        for (i, o) in self.spec.fields.iter().enumerate() {
            if !o.hidden.is_empty() && i < self.cache.fields.len() {
                out.filters
                    .push(self.column_filter(i as u32, &o.hidden, true));
            }
        }
        for flt in self.record_date_filters() {
            let field = self.column_of(flt.field);
            out.filters.push(FieldFilter {
                field,
                values: (self.cache.fields[field as usize].items.iter())
                    .filter(|v| {
                        group::number_of(v, self.sys)
                            .is_some_and(|d| date_matches(flt, d, self.labels.today, self.sys))
                    })
                    .cloned()
                    .collect(),
                exclude: false,
            });
        }
        if let Some(m) = self.model {
            out.filters.extend_from_slice(m.outer_filters());
        }
        out
    }

    /// Date filters compared record by record: on a field of no axis, or a grouped one.
    pub(super) fn record_date_filters(&self) -> Vec<&PivotFieldFilter> {
        self.spec
            .field_filters
            .iter()
            .filter(|x| {
                x.kind.is_date() && (self.grouped(x.field) || self.axis_of(x.field).is_none())
            })
            .collect()
    }

    /// The combinations `keep` of the items of `axis` down to `level`.
    pub(super) fn kept(&self, axis: Axis, level: usize, keep: &HashSet<Vec<u32>>) -> Kept {
        let fields = (self.axis_fields(axis)[..=level].iter())
            .map(|f| {
                let column = self.column_of(*f);
                let codes = (self.cache.fields[column as usize].items.iter())
                    .chain(std::iter::once(&CellValue::Empty))
                    .map(|v| (Key::of(v), self.item_of(*f, v)))
                    .collect();
                (column, Rc::new(codes))
            })
            .collect();
        Kept {
            axis,
            level,
            tuples: ItemTuples {
                fields,
                keep: Rc::new(keep.clone()),
            },
        }
    }

    /// The context of the cell of row items `row` and column items `col`.
    fn cell_context(
        &self,
        report: &CellContext,
        kept: &[Kept],
        row: &[u32],
        col: &[u32],
    ) -> CellContext {
        let mut ctx = report.clone();
        for (axis, key) in [(Axis::Row, row), (Axis::Col, col)] {
            for (f, x) in self.axis_fields(axis).iter().zip(key) {
                let v = self.items(*f).get(*x as usize).cloned().unwrap_or_default();
                ctx.filters.push(self.column_filter(*f, &[v], false));
            }
        }
        for k in kept {
            let key = if k.axis == Axis::Row { row } else { col };
            // A cell of one item at that level is one of the combinations already.
            if key.len() <= k.level {
                ctx.tuples.push(k.tuples.clone());
            }
        }
        ctx
    }

    /// Slots holding measures, with their field.
    fn measure_slots(&self) -> Vec<(usize, u32)> {
        let Some(m) = self.model else {
            return Vec::new();
        };
        (self.slot_fields.iter().enumerate())
            .filter(|(_, f)| m.is_measure(**f))
            .map(|(s, f)| (s, *f))
            .collect()
    }

    /// The measures of the items on `axis` in `agg` (aggregates by item path), for the value
    /// and top-N filters.
    pub(super) fn measure_items(
        &self,
        axis: Axis,
        kept: &[Kept],
        agg: &mut HashMap<Vec<u32>, Vec<Acc>>,
    ) {
        let slots = self.measure_slots();
        let Some(model) = self.model.filter(|_| !slots.is_empty()) else {
            return;
        };
        let report = self.report_context();
        for (key, accs) in agg.iter_mut() {
            let ctx = match axis {
                Axis::Row => self.cell_context(&report, kept, key, &[]),
                Axis::Col => self.cell_context(&report, kept, &[], key),
            };
            for (s, f) in &slots {
                accs[*s] = Acc::of_value(&model.measure(*f, &ctx));
            }
        }
    }

    /// Every report cell gets the measures evaluated in its context. A measure that may have
    /// a value without records (`COUNTROWS` of a dimension, `ALL`, constants) is evaluated
    /// for every pair of a row and a column of the report.
    pub(super) fn apply_model_measures(&mut self, kept: &[Kept]) {
        let slots = self.measure_slots();
        let Some(model) = self.model.filter(|_| !slots.is_empty()) else {
            return;
        };
        let report = self.report_context();
        let mut keys: Vec<CellKey> = self.cells.keys().cloned().collect();
        if slots.iter().any(|(_, f)| !model.needs_records(*f)) {
            let rows: Vec<&Vec<u32>> = (keys.iter())
                .filter(|k| k.1.is_empty())
                .map(|k| &k.0)
                .collect();
            let cols: Vec<&Vec<u32>> = (keys.iter())
                .filter(|k| k.0.is_empty())
                .map(|k| &k.1)
                .collect();
            if rows.len().saturating_mul(cols.len()) <= keys.len() + MAX_EMPTY_CELLS {
                let more: Vec<CellKey> = rows
                    .iter()
                    .flat_map(|r| cols.iter().map(move |c| ((*r).clone(), (*c).clone())))
                    .filter(|k| !self.cells.contains_key(k))
                    .collect();
                keys.extend(more);
            }
        }
        for key in keys {
            let ctx = self.cell_context(&report, kept, &key.0, &key.1);
            let values: Vec<(usize, Acc)> = slots
                .iter()
                .map(|(s, f)| (*s, Acc::of_value(&model.measure(*f, &ctx))))
                .collect();
            let known = self.cells.contains_key(&key);
            if !known && values.iter().all(|(_, a)| a.count == 0) {
                continue;
            }
            let empty = self.new_accs();
            let accs = self.cells.entry(key).or_insert(empty);
            for (s, a) in values {
                accs[s] = a;
            }
        }
    }

    /// Paths for the items of dimension tables that no record of `paths` has.
    ///
    /// # Errors
    /// Too many items without data to show.
    pub(super) fn virtual_paths(&self, paths: &[Path]) -> Result<Vec<Path>, String> {
        let Some(model) = self.model else {
            return Ok(Vec::new());
        };
        let slots = self.measure_slots();
        let measured = slots.iter().any(|(_, f)| !model.needs_records(*f));
        let mut out = Vec::new();
        let mut report = None;
        for axis in [Axis::Row, Axis::Col] {
            let fields = self.axis_fields(axis);
            // Levels whose field shows items without data.
            let all: Vec<usize> = (0..fields.len())
                .filter(|l| self.spec.field(fields[*l]).show_all)
                .collect();
            if fields.is_empty() || (!measured && all.is_empty()) {
                continue;
            }
            let report = report.get_or_insert_with(|| self.report_context());
            let columns: Vec<u32> = fields.iter().map(|f| self.column_of(*f)).collect();
            let Some(tuples) = model.combinations(&columns, report, MAX_TUPLES) else {
                if all.is_empty() {
                    continue;
                }
                return Err("too many items without data".into());
            };
            let mut seen: HashSet<Vec<u32>> = paths.iter().map(|p| p.key(axis).to_vec()).collect();
            // What the other fields have to be: items the report has anyway.
            let others = |k: &[u32]| -> Vec<u32> {
                (k.iter().enumerate())
                    .filter(|(l, _)| !all.contains(l))
                    .map(|(_, x)| *x)
                    .collect()
            };
            let present: HashSet<Vec<u32>> = seen.iter().map(|k| others(k)).collect();
            for t in tuples {
                let key: Vec<u32> = (fields.iter().zip(&t))
                    .map(|(f, v)| self.item_of(*f, v))
                    .collect();
                if !seen.insert(key.clone()) {
                    continue;
                }
                let shown = (!all.is_empty()
                    && (present.contains(&others(&key)) || all.len() == fields.len()))
                    || (measured && {
                        let ctx = match axis {
                            Axis::Row => self.cell_context(report, &[], &key, &[]),
                            Axis::Col => self.cell_context(report, &[], &[], &key),
                        };
                        slots
                            .iter()
                            .any(|(_, f)| !matches!(model.measure(*f, &ctx), CellValue::Empty))
                    });
                if shown {
                    let (row, col) = match axis {
                        Axis::Row => (key, Vec::new()),
                        Axis::Col => (Vec::new(), key),
                    };
                    out.push(Path {
                        rec: None,
                        row,
                        col,
                    });
                }
            }
        }
        Ok(out)
    }
}

/// The error of a measure that a calculated field reads.
pub(super) fn slot_error(m: &Measure, accs: &[Acc]) -> Option<CellValue> {
    let Measure::Calc(_, slots) = m else {
        return None;
    };
    slots
        .iter()
        .map(|(_, s)| &accs[*s])
        .find(|a| a.err != 0)
        .map(|a| CellValue::Error(super::code_err(a.err)))
}
