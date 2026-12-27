//! Conditional formats and validation rules that go with copied cells (ECMA-376 Part 1,
//! §18.3.1.18 `conditionalFormatting`, §18.3.1.32 `dataValidation`): a paste or the format
//! painter gives the target the rules of the source, their relative references moved with the
//! cells.

use bo_model::sheet::{
    CellRange, CellRef, CfRule, ConditionalFormat, Hyperlink, Sparkline, Workbook,
};

use crate::cf_manage::normalize;
use crate::validation::{cut_rules, disjoint, origin, rebase, without};

/// A block of cells copied over `to`, which it fills once or several times.
#[derive(Debug, Clone, Copy)]
pub struct RuleCopy {
    /// Sheet the cells come from.
    pub from_sheet: usize,
    /// The copied cells.
    pub from: CellRange,
    /// Sheet they go to.
    pub to_sheet: usize,
    /// The cells they go to.
    pub to: CellRange,
    /// Rows and columns are swapped.
    pub transpose: bool,
    /// The cells moved: their rules leave the source.
    pub cut: bool,
}

/// Ranges of a rule compared with each other when rules are merged.
const MAX_JOINED: usize = 2_000;
/// Most hyperlinks of a sheet (as many as the reference keeps).
const MAX_LINKS: usize = 65_530;
/// Most sparklines a paste makes.
const MAX_SPARKLINES: usize = 100_000;

fn common(a: CellRange, b: CellRange) -> Option<CellRange> {
    let first = CellRef::new(a.first.row.max(b.first.row), a.first.col.max(b.first.col));
    let last = CellRef::new(a.last.row.min(b.last.row), a.last.col.min(b.last.col));
    (first.row <= last.row && first.col <= last.col).then(|| CellRange::new(first, last))
}

impl RuleCopy {
    /// Rows and columns of one copy at the target.
    fn size(&self) -> (u32, u32) {
        let (h, w) = (self.from.rows(), self.from.cols());
        if self.transpose {
            (w, h)
        } else {
            (h, w)
        }
    }

    /// `part` of the copied cells in the first copy.
    fn moved(&self, part: CellRange) -> CellRange {
        let cell = |c: CellRef| {
            let (r, k) = (c.row - self.from.first.row, c.col - self.from.first.col);
            let (r, k) = if self.transpose { (k, r) } else { (r, k) };
            CellRef::new(self.to.first.row + r, self.to.first.col + k)
        };
        CellRange::new(cell(part.first), cell(part.last))
    }

    /// `part` in every copy; a part as high or as wide as the copied cells joins with its
    /// neighbours.
    fn everywhere(&self, part: CellRange) -> Vec<CellRange> {
        let p = self.moved(part);
        let (h, w) = self.size();
        let spans = |first: u32, last: u32, start: u32, end: u32, step: u32| {
            if last - first + 1 == step {
                vec![(start, end)]
            } else {
                (0..=end - start)
                    .step_by(step.max(1) as usize)
                    .map(|d| (first + d, last + d))
                    .collect()
            }
        };
        let to = self.to;
        let rows = spans(p.first.row, p.last.row, to.first.row, to.last.row, h);
        let cols = spans(p.first.col, p.last.col, to.first.col, to.last.col, w);
        rows.iter()
            .flat_map(|&(r0, r1)| {
                cols.iter().map(move |&(c0, c1)| {
                    CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1))
                })
            })
            // The last copy of the painter may be a part of one.
            .filter_map(|r| common(r, to))
            .collect()
    }

    /// The parts of `sqref` that are copied, where they were and where they go; `f` moves a
    /// formula written for `was` to the first of the new cells.
    fn plan(&self, sqref: &[CellRange], was: (u32, u32)) -> Option<Plan> {
        let parts: Vec<CellRange> = sqref.iter().filter_map(|r| common(*r, self.from)).collect();
        let first = parts.first()?.first;
        let new: Vec<CellRange> = parts.iter().flat_map(|p| self.everywhere(*p)).collect();
        let at = self.moved(CellRange::new(first, first)).first;
        Some(Plan {
            was,
            keep: self.cut && self.from_sheet == self.to_sheet,
            swap: self.transpose.then_some(bo_formula::Transposed {
                rows: (self.from.first.row, self.from.last.row),
                cols: (self.from.first.col, self.from.last.col),
                to: (self.to.first.row, self.to.first.col),
                cell: (first.row, first.col),
            }),
            first: (first.row, first.col),
            at: (at.row, at.col),
            top: new.first().map_or((0, 0), |r| (r.first.row, r.first.col)),
            new,
        })
    }

    /// Validation rules: the target has those of the copied cells, and only those. How many
    /// rules it got (the last ones of the sheet).
    pub fn validation(&self, wb: &mut Workbook) -> usize {
        let Some(source) = wb.sheets.get(self.from_sheet) else {
            return 0;
        };
        let mut new = Vec::new();
        for dv in &source.data_validations {
            let Some(plan) = self.plan(&dv.sqref, origin(dv)) else {
                continue;
            };
            let mut dv = dv.clone();
            for f in [&mut dv.formula1, &mut dv.formula2].into_iter().flatten() {
                *f = plan.formula(f);
            }
            dv.sqref = plan.new;
            if !self.cut {
                // `xr:uid` names one rule.
                dv.attrs.retain(|a| !a.0.ends_with(":uid"));
            }
            new.push(dv);
        }
        if self.cut {
            if let Some(ws) = wb.sheets.get_mut(self.from_sheet) {
                cut_rules(ws, &[self.from]);
            }
        }
        let n = new.len();
        if let Some(ws) = wb.sheets.get_mut(self.to_sheet) {
            cut_rules(ws, &[self.to]);
            ws.data_validations.extend(new);
        }
        n
    }

    /// Conditional formats: the target has those of the copied cells; with `merge` its own
    /// stay. Formats of pivot tables stay where they are. How many the sheet got (its last ones).
    pub fn conditional_formats(&self, wb: &mut Workbook, merge: bool) -> usize {
        let Some(source) = wb.sheets.get(self.from_sheet) else {
            return 0;
        };
        let same = self.from_sheet == self.to_sheet;
        let mut plans: Vec<(usize, ConditionalFormat, Plan)> = Vec::new();
        for (i, cf) in source.conditional_formats.iter().enumerate() {
            if cf.pivot {
                continue;
            }
            if let Some(plan) = self.plan(&cf.sqref, first_of(&cf.sqref)) {
                plans.push((i, cf.clone(), plan));
            }
        }
        let mut changed = !plans.is_empty();
        if self.cut {
            changed |= take_out(wb, self.from_sheet, self.from);
        }
        if !merge {
            changed |= take_out(wb, self.to_sheet, self.to);
        }
        if !changed {
            return 0;
        }
        let Some(ws) = wb.sheets.get_mut(self.to_sheet) else {
            return 0;
        };
        let mut added: Vec<ConditionalFormat> = Vec::new();
        for (i, mut cf, plan) in plans {
            // A rule that looks at one cell at a time takes the new cells in: the same rule
            // is not there twice. Scales and ranks compare the cells of their own range.
            // A part that moved tests what it tested, not what the rest does.
            let apart = same && self.cut && !ws.conditional_formats[i].sqref.is_empty();
            if same && !apart && cf.rules.iter().all(by_cell) {
                let old = &mut ws.conditional_formats[i];
                if old.sqref.is_empty() {
                    old.rules.clone_from(&cf.rules);
                    for f in old.rules.iter_mut().flat_map(|r| &mut r.formulas) {
                        *f = plan.formula(f);
                    }
                }
                let all: Vec<CellRange> = old.sqref.iter().chain(&plan.new).copied().collect();
                // The target was taken out of the rule before, unless rules are merged.
                old.sqref = if merge && all.len() <= MAX_JOINED {
                    disjoint(&all)
                } else {
                    all
                };
                continue;
            }
            for r in &mut cf.rules {
                // The id names the extended part of one rule ([MS-XLSX] CT_CfRule/@id).
                r.ext_id = None;
                if !self.cut {
                    r.attrs.retain(|a| !a.0.ends_with(":uid"));
                }
                for f in &mut r.formulas {
                    *f = plan.formula(f);
                }
            }
            cf.sqref = plan.new;
            added.push(cf);
        }
        if !same && !added.is_empty() {
            // Rules of another sheet go before those that are there.
            let n = added.iter().flat_map(|c| &c.rules).map(|r| r.priority);
            let n = n.max().unwrap_or(0).max(0);
            let raise = |p: &mut i32| *p = p.saturating_add(n);
            for r in ws.conditional_formats.iter_mut().flat_map(|c| &mut c.rules) {
                raise(&mut r.priority);
            }
            for c in ws
                .pivots
                .iter_mut()
                .flat_map(|p| &mut p.conditional_formats)
            {
                raise(&mut c.priority);
            }
        }
        let n = added.len();
        ws.conditional_formats.extend(added);
        for i in [self.from_sheet, self.to_sheet] {
            if let Some(ws) = wb.sheets.get_mut(i) {
                let was = ws.conditional_formats.len();
                ws.conditional_formats.retain(|c| !c.sqref.is_empty());
                if i == self.to_sheet || ws.conditional_formats.len() != was {
                    normalize(ws);
                }
            }
        }
        n
    }
}

impl RuleCopy {
    /// Hyperlinks (§18.3.1.47): the target has those of the copied cells; with `add` its own
    /// stay where the copied cells have none. A link over more cells than were cut stays.
    pub fn hyperlinks(&self, wb: &mut Workbook, add: bool) {
        let Some(source) = wb.sheets.get(self.from_sheet) else {
            return;
        };
        let mut new = Vec::new();
        for h in &source.hyperlinks {
            let Some(part) = common(h.range, self.from) else {
                continue;
            };
            if self.cut && part != h.range {
                continue;
            }
            for range in self.everywhere(part) {
                if new.len() < MAX_LINKS {
                    new.push(Hyperlink { range, ..h.clone() });
                }
            }
        }
        if self.cut {
            if let Some(ws) = wb.sheets.get_mut(self.from_sheet) {
                ws.hyperlinks
                    .retain(|h| common(h.range, self.from) != Some(h.range));
            }
        }
        let Some(ws) = wb.sheets.get_mut(self.to_sheet) else {
            return;
        };
        let to = |r: CellRange| {
            if !add {
                return without(&[r], &[self.to]);
            }
            let over: Vec<CellRange> = new.iter().filter_map(|n| common(n.range, r)).collect();
            without(&[r], &over)
        };
        ws.hyperlinks = std::mem::take(&mut ws.hyperlinks)
            .into_iter()
            .flat_map(|h| {
                let apart = common(h.range, self.to).is_none();
                let left = if apart { vec![h.range] } else { to(h.range) };
                left.into_iter()
                    .map(move |range| Hyperlink { range, ..h.clone() })
            })
            .collect();
        ws.hyperlinks.extend(new);
    }

    /// Sparklines ([MS-XLSX] `x14:sparkline`) of copied cells, their data as far away as
    /// before; those at the target are gone. Cut ones move with
    /// [`crate::block_move::BlockMove::belongings`].
    pub fn sparklines(&self, wb: &mut Workbook) {
        let Some(source) = wb.sheets.get(self.from_sheet) else {
            return;
        };
        let mut new = Vec::new();
        let mut count = 0;
        for g in &source.sparkline_groups {
            let mut own = Vec::new();
            for s in g
                .sparklines
                .iter()
                .filter(|s| self.from.contains(s.location))
            {
                for r in self.everywhere(CellRange::single(s.location)) {
                    // One that stands for a whole row or column of copies is each of them.
                    for row in r.first.row..=r.last.row {
                        for col in r.first.col..=r.last.col {
                            if count == MAX_SPARKLINES {
                                break;
                            }
                            count += 1;
                            let from = (s.location.row, s.location.col);
                            own.push(Sparkline {
                                formula: s.formula.as_deref().map(|f| rebase(f, from, (row, col))),
                                location: CellRef::new(row, col),
                            });
                        }
                    }
                }
            }
            if !own.is_empty() {
                let mut g = g.clone();
                g.sparklines = own;
                // The id names one group ([MS-XLSX] `xr2:uid`).
                g.attrs.retain(|(k, _)| k != "xr2:uid");
                new.push(g);
            }
        }
        let Some(ws) = wb.sheets.get_mut(self.to_sheet) else {
            return;
        };
        for g in &mut ws.sparkline_groups {
            g.sparklines.retain(|s| !self.to.contains(s.location));
        }
        ws.sparkline_groups.retain(|g| !g.sparklines.is_empty());
        ws.sparkline_groups.extend(new);
    }
}

struct Plan {
    /// The cell the formulas of the rule are written for.
    was: (u32, u32),
    /// The first copied cell of the rule, and where it goes.
    first: (u32, u32),
    at: (u32, u32),
    /// The cells moved on their sheet: the rule tests what it tested, references to the cells
    /// follow with all others.
    keep: bool,
    /// Rows and columns are swapped.
    swap: Option<bo_formula::Transposed>,
    /// The first cell of the new ranges.
    top: (u32, u32),
    new: Vec<CellRange>,
}

impl Plan {
    fn formula(&self, f: &str) -> String {
        let here = rebase(f, self.was, self.first);
        if self.keep {
            return here;
        }
        // Its place in the rule, then the cell the new ranges start with.
        let there = match &self.swap {
            Some(t) => crate::formula::transposed(&here, t).unwrap_or(here),
            None => rebase(&here, self.first, self.at),
        };
        rebase(&there, self.at, self.top)
    }
}

fn first_of(sqref: &[CellRange]) -> (u32, u32) {
    sqref.first().map_or((0, 0), |r| (r.first.row, r.first.col))
}

/// Whether a rule tests each cell by itself (§18.18.12 ST_CfType).
fn by_cell(r: &CfRule) -> bool {
    matches!(
        r.kind.as_str(),
        "cellIs"
            | "expression"
            | "containsText"
            | "notContainsText"
            | "beginsWith"
            | "endsWith"
            | "containsBlanks"
            | "notContainsBlanks"
            | "containsErrors"
            | "notContainsErrors"
            | "timePeriod"
    )
}

/// Takes `cut` out of the conditional formats of a sheet; emptied ones stay in the list.
/// Whether there was one.
fn take_out(wb: &mut Workbook, sheet: usize, cut: CellRange) -> bool {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return false;
    };
    let mut changed = false;
    for cf in ws.conditional_formats.iter_mut().filter(|c| !c.pivot) {
        let was = first_of(&cf.sqref);
        let left = without(&cf.sqref, &[cut]);
        if left == cf.sqref {
            continue;
        }
        changed = true;
        cf.sqref = left;
        let now = first_of(&cf.sqref);
        if now == was || cf.sqref.is_empty() {
            continue;
        }
        for f in cf.rules.iter_mut().flat_map(|r| &mut r.formulas) {
            *f = rebase(f, was, now);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::DataValidation;

    fn range(a1: &str) -> CellRange {
        CellRange::parse(a1).unwrap()
    }

    fn rule(kind: &str, formula: &str, priority: i32) -> CfRule {
        CfRule {
            kind: kind.into(),
            priority,
            formulas: vec![formula.into()],
            ..CfRule::default()
        }
    }

    fn workbook() -> Workbook {
        let mut wb = Workbook::new();
        let block = |at: &str, r: CfRule| ConditionalFormat {
            sqref: vec![range(at)],
            rules: vec![r],
            ..ConditionalFormat::default()
        };
        wb.sheets[0].conditional_formats = vec![
            block("A1:A5", rule("expression", "A1>$C1", 1)),
            block("A1:A5", rule("top10", "", 2)),
            block("E1:E9", rule("cellIs", "3", 3)),
        ];
        wb
    }

    fn copy(from: &str, to: &str) -> RuleCopy {
        RuleCopy {
            from_sheet: 0,
            from: range(from),
            to_sheet: 0,
            to: range(to),
            transpose: false,
            cut: false,
        }
    }

    fn list(wb: &Workbook) -> Vec<(String, String)> {
        let text = |c: &ConditionalFormat| {
            let at: Vec<String> = c.sqref.iter().map(ToString::to_string).collect();
            (
                at.join(" "),
                format!("{} {}", c.rules[0].kind, c.rules[0].formulas[0]),
            )
        };
        wb.sheets[0].conditional_formats.iter().map(text).collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
    }

    #[test]
    fn copied_cells_bring_their_rules() {
        let mut wb = workbook();
        copy("A2:A3", "E2:E5").conditional_formats(&mut wb, false);
        assert_eq!(
            list(&wb),
            pairs(&[
                ("A1:A5 E2:E5", "expression A1>$C1"),
                ("A1:A5", "top10 "),
                ("E1 E6:E9", "cellIs 3"),
                ("E2:E5", "top10 "),
            ])
        );
        // The rule of the cells there stays when the formats are merged.
        let mut wb = workbook();
        copy("A2:A3", "E2:E3").conditional_formats(&mut wb, true);
        assert_eq!(list(&wb)[2], pairs(&[("E1:E9", "cellIs 3")])[0]);
        assert_eq!(list(&wb).len(), 4);
        // Cells without rules take them away.
        let mut wb = workbook();
        copy("H1", "A1:A5").conditional_formats(&mut wb, false);
        assert_eq!(list(&wb), pairs(&[("E1:E9", "cellIs 3")]));
        assert_eq!(wb.sheets[0].conditional_formats[0].rules[0].priority, 1);
    }

    #[test]
    fn moved_cells_and_the_first_cell_keep_the_test() {
        let mut wb = workbook();
        let cut = RuleCopy {
            cut: true,
            ..copy("A1:A2", "G4:G5")
        };
        cut.conditional_formats(&mut wb, false);
        assert_eq!(list(&wb)[0], pairs(&[("A3:A5", "expression A3>$C3")])[0]);
        // The formula reads the cells it read; those that moved follow with all references.
        assert!(list(&wb).contains(&pairs(&[("G4:G5", "expression A1>$C1")])[0]));
        // All of it moved.
        let mut wb = workbook();
        let cut = RuleCopy {
            cut: true,
            ..copy("A1:A5", "B2:B6")
        };
        cut.conditional_formats(&mut wb, false);
        assert_eq!(list(&wb)[0], pairs(&[("B2:B6", "expression A1>$C1")])[0]);
    }

    #[test]
    fn copies_on_another_sheet_go_first() {
        let mut wb = workbook();
        let mut other = wb.sheets[0].clone();
        other.name = "Other".into();
        other.conditional_formats.truncate(1);
        wb.sheets.push(other);
        let to = RuleCopy {
            to_sheet: 1,
            transpose: true,
            ..copy("A1:A5", "B2:F2")
        };
        to.conditional_formats(&mut wb, false);
        let cfs = &wb.sheets[1].conditional_formats;
        let seen: Vec<(String, i32)> = cfs
            .iter()
            .map(|c| (c.sqref[0].to_string(), c.rules[0].priority))
            .collect();
        assert_eq!(
            seen,
            [
                ("A1:A5".into(), 3),
                ("B2:F2".into(), 1),
                ("B2:F2".into(), 2)
            ]
        );
    }

    #[test]
    fn validation_goes_with_the_cells() {
        let mut wb = Workbook::new();
        let dv = |at: &str, f: &str| DataValidation {
            sqref: vec![range(at)],
            formula1: Some(f.into()),
            ..DataValidation::default()
        };
        wb.sheets[0].data_validations = vec![dv("A1:A5", "B1>2"), dv("D1:D9", "9")];
        copy("A2:B3", "D3:E6").validation(&mut wb);
        let seen: Vec<(String, String)> = wb.sheets[0]
            .data_validations
            .iter()
            .map(|d| {
                let at: Vec<String> = d.sqref.iter().map(ToString::to_string).collect();
                (at.join(" "), d.formula1.clone().unwrap_or_default())
            })
            .collect();
        assert_eq!(
            seen,
            pairs(&[("A1:A5", "B1>2"), ("D1:D2 D7:D9", "9"), ("D3:D6", "E3>2")])
        );
    }
}
