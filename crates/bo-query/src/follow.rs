//! A column a query reads got another name (the header of its source table was edited): the
//! steps follow it. Where the old name matters beyond this query's own references (columns
//! matched by name, names turned into values, parts named after the column) a rename step
//! brings it back, so that what comes after is unchanged.

use crate::def::{Rename, Step};
use crate::formula::TABLE_NAME;
use bo_formula::ast::StructItem;
use bo_formula::{format, parse, Expr};

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn has(list: &[String], name: &str) -> bool {
    list.iter().any(|c| same(c, name))
}

/// `formula` with the query's column `old` called `new`.
fn in_formula(formula: &str, old: &str, new: &str) -> String {
    let Ok(expr) = parse(formula) else {
        return formula.to_owned();
    };
    let ren = |c: String| if same(&c, old) { new.to_owned() } else { c };
    let out = expr.clone().map(&mut |e| match e {
        Expr::Structured(mut s)
            if s.table
                .as_ref()
                .is_none_or(|t| t.eq_ignore_ascii_case(TABLE_NAME)) =>
        {
            s.items = (s.items.into_iter())
                .map(|i| match i {
                    StructItem::Column(c) => StructItem::Column(ren(c)),
                    StructItem::ColumnRange(a, b) => StructItem::ColumnRange(ren(a), ren(b)),
                    other => other,
                })
                .collect();
            Expr::Structured(s)
        }
        other => other,
    });
    if out == expr {
        return formula.to_owned();
    }
    let text = short_rows(&format(&out));
    if formula.trim_start().starts_with('=') && !text.starts_with('=') {
        format!("={text}")
    } else {
        text
    }
}

/// `[[#This Row],[Qty]]` as people type it: `[@Qty]`, `[@[Unit price]]`.
fn short_rows(text: &str) -> String {
    const LONG: &str = "[[#This Row],[";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(LONG) {
        let name = &rest[i + LONG.len()..];
        let Some(end) = name.find("]]") else { break };
        out.push_str(&rest[..i]);
        let (name, tail) = (&name[..end], &name[end + 2..]);
        if name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            out.push_str("[@");
            out.push_str(name);
            out.push(']');
        } else {
            out.push_str("[@[");
            out.push_str(name);
            out.push_str("]]");
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// The names a step gives to columns it makes.
fn makes(step: &Step) -> Vec<&str> {
    match step {
        Step::RenameColumns { renames } => renames.iter().map(|r| r.to.as_str()).collect(),
        Step::GroupBy { aggregates, .. } => aggregates.iter().map(|a| a.name.as_str()).collect(),
        Step::Unpivot {
            attribute, value, ..
        } => vec![attribute, value],
        Step::AddColumn { name, .. }
        | Step::ExtractText { name, .. }
        | Step::MergeColumns { name, .. }
        | Step::DuplicateColumn { name, .. }
        | Step::IndexColumn { name, .. }
        | Step::DatePart { name, .. } => vec![name],
        _ => Vec::new(),
    }
}

/// What a step does with the column.
enum Fate {
    /// It is still there under its name.
    Lives,
    /// It is gone, or has a name of its own from here on.
    Ends,
    /// The step needs the old name.
    NeedsOld,
}

fn through(step: &mut Step, old: &str, new: &str) -> Fate {
    // The new name is taken by a column made here.
    let renames_it = matches!(step, Step::RenameColumns { renames } if renames.iter().any(|r| same(&r.from, old)));
    if !renames_it && makes(step).iter().any(|n| same(n.trim(), new)) {
        return Fate::NeedsOld;
    }
    let one = |c: &mut String| {
        let hit = same(c, old);
        if hit {
            new.clone_into(c);
        }
        hit
    };
    let all = |l: &mut Vec<String>| l.iter_mut().filter_map(|c| one(c).then_some(())).count() > 0;
    match step {
        Step::PromoteHeaders | Step::Transpose => return Fate::Ends,
        Step::DemoteHeaders | Step::Append { .. } => return Fate::NeedsOld,
        Step::ChangeType { columns, .. } => {
            for c in columns {
                one(&mut c.column);
            }
        }
        Step::FilterRows { column, .. }
        | Step::ExtractText { column, .. }
        | Step::DuplicateColumn { column, .. }
        | Step::DatePart { column, .. } => {
            one(column);
        }
        Step::RemoveColumns { columns } | Step::MergeColumns { columns, .. } => {
            if all(columns) {
                return Fate::Ends;
            }
        }
        Step::KeepColumns { columns } => {
            if !all(columns) {
                return Fate::Ends;
            }
        }
        Step::RenameColumns { renames } => {
            let mut hit = false;
            for r in renames.iter_mut() {
                hit = one(&mut r.from) || hit;
            }
            renames.retain(|r| r.from != r.to);
            if hit {
                return Fate::Ends;
            }
        }
        Step::SplitColumn { column, .. } => {
            // Its parts are named after it.
            if same(column, old) {
                return Fate::NeedsOld;
            }
        }
        Step::GroupBy { keys, aggregates } => {
            for a in aggregates {
                one(&mut a.column);
            }
            if !all(keys) {
                return Fate::Ends;
            }
        }
        Step::Sort { keys } => {
            for k in keys {
                one(&mut k.column);
            }
        }
        Step::Merge { left_keys, .. } => {
            all(left_keys);
        }
        Step::Unpivot { columns, other, .. } => {
            // The names of the unpivoted columns become values.
            if has(columns, old) != *other {
                return Fate::NeedsOld;
            }
            all(columns);
        }
        Step::AddColumn { formula, .. } => *formula = in_formula(formula, old, new),
        Step::Pivot { column, value, .. } => {
            let (a, b) = (one(column), one(value));
            if a || b {
                return Fate::Ends;
            }
        }
        Step::ReorderColumns { columns }
        | Step::ReplaceValues { columns, .. }
        | Step::RemoveDuplicates { columns }
        | Step::Fill { columns, .. }
        | Step::TransformText { columns, .. }
        | Step::Round { columns, .. }
        | Step::RemoveErrors { columns }
        | Step::ReplaceErrors { columns, .. } => {
            all(columns);
        }
        Step::KeepTop { .. }
        | Step::RemoveTop { .. }
        | Step::RemoveBlankRows
        | Step::KeepBottom { .. }
        | Step::RemoveBottom { .. }
        | Step::ReverseRows
        | Step::IndexColumn { .. } => {}
    }
    Fate::Lives
}

fn back(old: &str, new: &str) -> Step {
    Step::RenameColumns {
        renames: vec![Rename {
            from: new.to_owned(),
            to: old.to_owned(),
        }],
    }
}

/// Column `old` coming into `steps` is now called `new`. `keep_result`: the result must go on
/// using the old name. Returns whether the result's column has the new name.
pub fn rename_column(steps: &mut Vec<Step>, old: &str, new: &str, keep_result: bool) -> bool {
    if old == new {
        return false;
    }
    for i in 0..steps.len() {
        match through(&mut steps[i], old, new) {
            Fate::Lives => {}
            Fate::Ends => {
                // A rename that gives a column the name it now has does nothing.
                if matches!(&steps[i], Step::RenameColumns { renames } if renames.is_empty()) {
                    steps.remove(i);
                }
                return false;
            }
            Fate::NeedsOld => {
                steps.insert(i, back(old, new));
                return false;
            }
        }
    }
    if keep_result {
        steps.push(back(old, new));
        return false;
    }
    true
}

/// Column `old` of query `query` is now called `new`: the merge steps of another query that
/// bring it in follow; the result of those steps keeps the old name. Returns whether anything
/// changed.
pub fn rename_merged(steps: &mut Vec<Step>, query: &str, old: &str, new: &str) -> bool {
    let mut hit = false;
    let mut i = 0;
    while i < steps.len() {
        if let Step::Merge {
            query: q,
            right_keys,
            columns,
            ..
        } = &mut steps[i]
        {
            if same(q, query) {
                let brought = if columns.is_empty() {
                    !has(right_keys, old)
                } else {
                    has(columns, old)
                };
                for c in right_keys.iter_mut().chain(columns) {
                    if same(c, old) {
                        new.clone_into(c);
                        hit = true;
                    }
                }
                if brought {
                    i += 1;
                    steps.insert(i, back(old, new));
                    hit = true;
                }
            }
        }
        i += 1;
    }
    hit
}

#[cfg(test)]
mod tests {
    // Tests may unwrap: a panic is a test failure.
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::{json, Value};

    fn run(steps: Value) -> (Value, bool) {
        let mut s: Vec<Step> = serde_json::from_value(steps).unwrap();
        let alive = rename_column(&mut s, "Qty", "Amount", false);
        (serde_json::to_value(&s).unwrap(), alive)
    }

    fn brings_back() -> Value {
        json!({"op": "renameColumns", "renames": [{"from": "Amount", "to": "Qty"}]})
    }

    #[test]
    fn references_follow_through_the_steps() {
        let (s, alive) = run(json!([
            {"op": "filterRows", "column": "qty", "condition": "greaterThan", "value": "1"},
            {"op": "addColumn", "name": "Double", "formula": "=[@Qty]*2+[@Id]"},
            {"op": "groupBy", "keys": ["Item", "Qty"],
             "aggregates": [{"name": "N", "column": "Qty", "op": "sum"}]},
            {"op": "sort", "keys": [{"column": "Qty", "descending": true}]}
        ]));
        assert!(alive);
        assert_eq!(s[0]["column"], "Amount");
        assert_eq!(s[1]["formula"], "=[@Amount]*2+[@Id]");
        assert_eq!(s[2]["keys"], json!(["Item", "Amount"]));
        assert_eq!(s[2]["aggregates"][0]["column"], "Amount");
        assert_eq!(s[3]["keys"][0]["column"], "Amount");
    }

    #[test]
    fn formulas_keep_the_way_they_are_typed() {
        for (from, new, want) in [
            ("=[@Qty]*2+[@Id]", "Unit price", "=[@[Unit price]]*2+[@Id]"),
            ("=SUM([Qty])&\"[Qty]\"", "N", "=SUM([N])&\"[Qty]\""),
            ("=[@Id]", "N", "=[@Id]"),
        ] {
            let got = in_formula(from, "Qty", new);
            assert_eq!(got, want);
            assert!(parse(&got).is_ok());
        }
    }

    #[test]
    fn a_column_that_ends_is_not_followed_further() {
        let (s, alive) = run(json!([
            {"op": "renameColumns", "renames": [{"from": "Qty", "to": "Count"}]},
            {"op": "addColumn", "name": "Qty", "formula": "=1"},
            {"op": "removeColumns", "columns": ["Qty"]}
        ]));
        assert!(!alive);
        assert_eq!(s[0]["renames"][0]["from"], "Amount");
        assert_eq!(s[2]["columns"], json!(["Qty"]));
        // The query already called it that.
        let (s, alive) = run(json!([
            {"op": "renameColumns", "renames": [{"from": "Qty", "to": "Amount"}]},
            {"op": "keepTop", "count": 2}
        ]));
        assert!(!alive);
        assert_eq!(s, json!([{"op": "keepTop", "count": 2}]));
    }

    #[test]
    fn steps_that_need_the_old_name_get_it_back() {
        for step in [
            json!({"op": "splitColumn", "column": "Qty", "delimiter": "-"}),
            json!({"op": "append", "queries": ["Other"]}),
            json!({"op": "unpivot", "columns": ["Id"], "other": true, "attribute": "A", "value": "V"}),
            json!({"op": "addColumn", "name": "Amount", "formula": "=[@Qty]*2"}),
        ] {
            let (s, alive) = run(json!([step.clone()]));
            assert!(!alive, "{step}");
            assert_eq!(s, json!([brings_back(), step]));
        }
    }

    #[test]
    fn merged_columns_keep_their_name_in_the_result() {
        let mut s: Vec<Step> = serde_json::from_value(json!([
            {"op": "merge", "query": "Stock", "leftKeys": ["Id"], "rightKeys": ["Id"],
             "kind": "leftOuter", "columns": ["Qty"]}
        ]))
        .unwrap();
        assert!(rename_merged(&mut s, "stock", "Qty", "Amount"));
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v[0]["columns"], json!(["Amount"]));
        assert_eq!(v[1], brings_back());
        assert!(rename_merged(&mut s, "Stock", "Id", "Key"));
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(
            (v[0]["rightKeys"][0].as_str(), v.as_array().unwrap().len()),
            (Some("Key"), 2)
        );
    }
}
