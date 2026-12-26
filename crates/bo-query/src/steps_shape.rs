//! Steps that reshape a table, fill it, or work on text, dates, numbers and errors (the ones
//! that need no other query and no formula).

use crate::def::Step;
use crate::steps::{aggregate, col, cols, retype};
use crate::value::{unique_names, ColType, QTable, Val};
use crate::QueryError;
use bo_formula::date::{serial_to_ymd, weekday_sun0, ymd_to_serial};
use bo_formula::DateSystem;
use std::collections::HashMap;

/// Columns a sheet can hold (ECMA-376 Part 1, §18.3.1.73): more would not load.
const MAX_COLUMNS: usize = 16_384;

fn invalid(what: impl Into<String>) -> QueryError {
    QueryError::Step(what.into())
}

fn new_name(t: &QTable, name: &str) -> Result<String, QueryError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("empty column name"));
    }
    if t.col(name).is_some() {
        return Err(invalid(format!("duplicate column {name}")));
    }
    Ok(name.to_owned())
}

/// `cols`, or every column when none is listed.
fn cols_or_all(t: &QTable, names: &[String]) -> Result<Vec<usize>, QueryError> {
    if names.is_empty() {
        Ok((0..t.columns.len()).collect())
    } else {
        cols(t, names)
    }
}

/// Put `vals` in column `i`, or in a new column `name` right after it.
fn put_column(
    mut t: QTable,
    i: usize,
    name: &str,
    ty: ColType,
    vals: Vec<Val>,
) -> Result<QTable, QueryError> {
    let at = if name.trim().is_empty() {
        i
    } else {
        let name = new_name(&t, name)?;
        t.columns.insert(i + 1, name);
        t.types.insert(i + 1, ty);
        for r in &mut t.rows {
            r.insert(i + 1, Val::Null);
        }
        i + 1
    };
    t.types[at] = ty;
    for (r, v) in t.rows.iter_mut().zip(vals) {
        r[at] = v;
    }
    Ok(t)
}

/// Apply one of these steps.
pub(crate) fn apply(step: &Step, mut t: QTable) -> Result<QTable, QueryError> {
    match step {
        Step::KeepBottom { count } => {
            let n = t.rows.len().saturating_sub(*count);
            t.rows.drain(..n);
        }
        Step::RemoveBottom { count } => {
            let n = t.rows.len().saturating_sub(*count);
            t.rows.truncate(n);
        }
        Step::ReverseRows => t.rows.reverse(),
        Step::Transpose => return transpose(&t),
        Step::Fill { columns, up } => {
            for i in cols(&t, columns)? {
                let mut last = Val::Null;
                let mut visit = |r: &mut Vec<Val>| {
                    if r[i].is_blank() {
                        r[i] = last.clone();
                    } else {
                        last = r[i].clone();
                    }
                };
                if *up {
                    t.rows.iter_mut().rev().for_each(&mut visit);
                } else {
                    t.rows.iter_mut().for_each(&mut visit);
                }
            }
        }
        Step::Pivot {
            column,
            value,
            aggregate,
        } => return pivot(&t, column, value, aggregate),
        Step::TransformText { columns, how } => {
            let f = text_change(how)?;
            for i in cols(&t, columns)? {
                for r in &mut t.rows {
                    if let Val::Text(s) = &r[i] {
                        r[i] = Val::Text(f(s));
                    }
                }
            }
        }
        Step::ExtractText {
            column,
            how,
            count,
            start,
            delimiter,
            name,
        } => {
            let i = col(&t, column)?;
            if matches!(how.as_str(), "before" | "after" | "afterLast") && delimiter.is_empty() {
                return Err(invalid("empty delimiter"));
            }
            let part = Extract {
                how,
                count: count.unwrap_or(1),
                start: start.unwrap_or(1).max(1),
                delimiter,
            };
            let vals = (t.rows.iter())
                .map(|r| part.of(&r[i]))
                .collect::<Result<_, _>>()?;
            let ty = if how == "length" {
                ColType::Integer
            } else {
                ColType::Text
            };
            return put_column(t, i, name, ty, vals);
        }
        Step::MergeColumns {
            columns,
            separator,
            name,
        } => return merge_columns(t, columns, separator, name),
        Step::DuplicateColumn { column, name } => {
            let i = col(&t, column)?;
            let name = new_name(&t, name)?;
            t.columns.push(name);
            t.types.push(t.types[i]);
            for r in &mut t.rows {
                r.push(r[i].clone());
            }
        }
        Step::IndexColumn { name, start, step } => {
            let name = new_name(&t, name)?;
            t.columns.push(name);
            t.types.push(ColType::Integer);
            for (k, r) in t.rows.iter_mut().enumerate() {
                r.push(Val::Num(*start as f64 + k as f64 * *step as f64));
            }
        }
        Step::Round { columns, digits } => {
            if digits.abs() > 15 {
                return Err(invalid(format!("digits {digits}")));
            }
            let p = 10f64.powi(*digits);
            for i in cols(&t, columns)? {
                for r in &mut t.rows {
                    if let Val::Num(n) = r[i] {
                        // One unit in the last place up, so 1.005 (stored just below) rounds
                        // to 1.01 as it reads.
                        r[i] = Val::Num((n * p * (1.0 + f64::EPSILON)).round() / p);
                    }
                }
            }
        }
        Step::DatePart { column, part, name } => {
            let i = col(&t, column)?;
            let vals = (t.rows.iter())
                .map(|r| date_part(&r[i], part))
                .collect::<Result<_, _>>()?;
            let ty = match part.as_str() {
                "date" | "monthStart" => ColType::Date,
                "time" => ColType::Number,
                _ => ColType::Integer,
            };
            return put_column(t, i, name, ty, vals);
        }
        Step::RemoveErrors { columns } => {
            let idx = cols_or_all(&t, columns)?;
            t.rows
                .retain(|r| !idx.iter().any(|&i| matches!(r[i], Val::Err(_))));
        }
        Step::ReplaceErrors { columns, value } => {
            for i in cols_or_all(&t, columns)? {
                let with = if value.is_empty() {
                    Val::Null
                } else {
                    retype(value, t.types[i])
                };
                for r in &mut t.rows {
                    if matches!(r[i], Val::Err(_)) {
                        r[i] = with.clone();
                    }
                }
            }
        }
        // The other steps are applied by `steps::apply`.
        _ => return Err(invalid("not a reshaping step")),
    }
    Ok(t)
}

fn transpose(t: &QTable) -> Result<QTable, QueryError> {
    if t.rows.len() > MAX_COLUMNS {
        return Err(invalid(format!("{} columns", t.rows.len())));
    }
    let rows: Vec<Vec<Val>> = (0..t.columns.len())
        .map(|i| t.rows.iter().map(|r| r[i].clone()).collect())
        .collect();
    let names = (1..=t.rows.len()).map(|k| format!("Column{k}")).collect();
    Ok(QTable::new(names, rows))
}

fn pivot(t: &QTable, column: &str, value: &str, op: &str) -> Result<QTable, QueryError> {
    let (c, v) = (col(t, column)?, col(t, value)?);
    if c == v {
        return Err(invalid("the names and the values are the same column"));
    }
    let keep: Vec<usize> = (0..t.columns.len())
        .filter(|i| *i != c && *i != v)
        .collect();
    // New columns and rows in the order they first appear.
    let mut heads: Vec<String> = Vec::new();
    let mut head_at: HashMap<String, usize> = HashMap::new();
    let mut rows: Vec<Vec<Val>> = Vec::new();
    let mut row_at: HashMap<Vec<String>, usize> = HashMap::new();
    let mut cells: HashMap<(usize, usize), Vec<&Val>> = HashMap::new();
    for r in &t.rows {
        let key = keep.iter().map(|&i| r[i].key()).collect();
        let ri = *row_at.entry(key).or_insert_with(|| {
            rows.push(keep.iter().map(|&i| r[i].clone()).collect());
            rows.len() - 1
        });
        // A blank name makes no column; its row stays.
        if r[c].is_blank() {
            continue;
        }
        let hi = *head_at.entry(r[c].key()).or_insert_with(|| {
            heads.push(r[c].display());
            heads.len() - 1
        });
        cells.entry((ri, hi)).or_default().push(&r[v]);
    }
    if keep.len() + heads.len() > MAX_COLUMNS {
        return Err(invalid(format!("{} columns", keep.len() + heads.len())));
    }
    for (ri, row) in rows.iter_mut().enumerate() {
        for hi in 0..heads.len() {
            row.push(match cells.get(&(ri, hi)) {
                Some(vals) => aggregate(op, vals.len(), vals)?,
                None => Val::Null,
            });
        }
    }
    let ty = match op {
        "count" | "countDistinct" => ColType::Integer,
        "min" | "max" => t.types[v],
        _ => ColType::Number,
    };
    let mut names: Vec<String> = keep.iter().map(|&i| t.columns[i].clone()).collect();
    let mut types: Vec<ColType> = keep.iter().map(|&i| t.types[i]).collect();
    types.resize(keep.len() + heads.len(), ty);
    names.extend(heads);
    Ok(QTable {
        columns: unique_names(names),
        types,
        rows,
    })
}

fn text_change(how: &str) -> Result<fn(&str) -> String, QueryError> {
    Ok(match how {
        "trim" => |s| s.trim().to_owned(),
        "clean" => |s| s.chars().filter(|c| !c.is_control()).collect(),
        "upper" => |s| s.to_uppercase(),
        "lower" => |s| s.to_lowercase(),
        "proper" => |s| {
            let mut out = String::with_capacity(s.len());
            let mut inside = false;
            for c in s.chars() {
                if inside {
                    out.extend(c.to_lowercase());
                } else {
                    out.extend(c.to_uppercase());
                }
                inside = c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
            }
            out
        },
        other => return Err(invalid(format!("unknown text change {other}"))),
    })
}

struct Extract<'a> {
    how: &'a str,
    count: usize,
    start: usize,
    delimiter: &'a str,
}

impl Extract<'_> {
    fn of(&self, v: &Val) -> Result<Val, QueryError> {
        if matches!(v, Val::Null | Val::Err(_)) {
            return Ok(v.clone());
        }
        let s = v.display();
        let len = s.chars().count();
        let part = |from: usize, n: usize| s.chars().skip(from).take(n).collect::<String>();
        Ok(Val::Text(match self.how {
            "first" => part(0, self.count),
            "last" => part(len.saturating_sub(self.count), self.count),
            "range" => part(self.start - 1, self.count),
            // Without the delimiter: all of it before, nothing after.
            "before" => s
                .split(self.delimiter)
                .next()
                .unwrap_or_default()
                .to_owned(),
            "after" => (s.split_once(self.delimiter)).map_or_else(String::new, |x| x.1.to_owned()),
            "afterLast" => {
                (s.rsplit_once(self.delimiter)).map_or_else(String::new, |x| x.1.to_owned())
            }
            "length" => return Ok(Val::Num(len as f64)),
            other => return Err(invalid(format!("unknown text part {other}"))),
        }))
    }
}

fn merge_columns(
    mut t: QTable,
    columns: &[String],
    separator: &str,
    name: &str,
) -> Result<QTable, QueryError> {
    let idx = cols(&t, columns)?;
    let Some(&at) = idx.iter().min() else {
        return Err(invalid("no columns"));
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("empty column name"));
    }
    if t.col(name).is_some_and(|i| !idx.contains(&i)) {
        return Err(invalid(format!("duplicate column {name}")));
    }
    for r in &mut t.rows {
        let joined = (idx.iter())
            .map(|&i| r[i].display())
            .collect::<Vec<_>>()
            .join(separator);
        let blank = idx.iter().all(|&i| r[i].is_blank());
        r[at] = if blank { Val::Null } else { Val::Text(joined) };
    }
    name.clone_into(&mut t.columns[at]);
    t.types[at] = ColType::Text;
    let keep: Vec<usize> = (0..t.columns.len())
        .filter(|i| *i == at || !idx.contains(i))
        .collect();
    Ok(crate::steps::project(t, &keep))
}

fn date_part(v: &Val, part: &str) -> Result<Val, QueryError> {
    let serial = match v {
        Val::Null | Val::Err(_) => return Ok(v.clone()),
        Val::Date(n) | Val::Num(n) => Some(*n),
        Val::Text(s) if s.trim().is_empty() => return Ok(Val::Null),
        Val::Text(s) => crate::value::parse_date(s, false),
        Val::Bool(_) => None,
    };
    let fail = Val::Err("#VALUE!".into());
    let Some(n) = serial else { return Ok(fail) };
    let day = n.floor();
    let Some((y, m, d)) = serial_to_ymd(day, DateSystem::Date1900) else {
        return Ok(fail);
    };
    Ok(match part {
        "year" => Val::Num(y as f64),
        "quarter" => Val::Num(f64::from((m - 1) / 3 + 1)),
        "month" => Val::Num(f64::from(m)),
        "day" => Val::Num(f64::from(d)),
        "weekday" => Val::Num(f64::from(
            (weekday_sun0(day, DateSystem::Date1900) + 6) % 7 + 1,
        )),
        "date" => Val::Date(day),
        "monthStart" => ymd_to_serial(y, m, 1, DateSystem::Date1900).map_or(fail, Val::Date),
        "time" => Val::Num(n - day),
        other => return Err(invalid(format!("unknown date part {other}"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(columns: &[&str], rows: &[&[&str]]) -> QTable {
        let cell = |s: &&str| match s.parse::<f64>() {
            _ if s.is_empty() => Val::Null,
            Ok(n) => Val::Num(n),
            Err(_) if s.starts_with('#') => Val::Err((*s).into()),
            Err(_) => Val::Text((*s).into()),
        };
        let rows = rows.iter().map(|r| r.iter().map(cell).collect()).collect();
        QTable::new(columns.iter().map(|c| (*c).to_owned()).collect(), rows)
    }

    /// The step from its JSON form, applied; rows as shown text, names first.
    fn run(json: &str, t: &QTable) -> Vec<Vec<String>> {
        let step: Step = serde_json::from_str(json).unwrap();
        let again = serde_json::to_string(&step).unwrap();
        assert_eq!(serde_json::from_str::<Step>(&again).unwrap(), step);
        let out = crate::steps::apply(&step, t.clone(), &|n| Err(QueryError::Query(n.into())))
            .unwrap_or_else(|e| panic!("{json}: {e}"));
        let mut all = vec![out.columns.clone()];
        all.extend(
            out.rows
                .iter()
                .map(|r| r.iter().map(Val::display).collect()),
        );
        assert!(out.rows.iter().all(|r| r.len() == out.columns.len()));
        assert_eq!(out.types.len(), out.columns.len());
        all
    }

    fn fails(json: &str, t: &QTable) -> bool {
        let step: Step = serde_json::from_str(json).unwrap();
        apply(&step, t.clone()).is_err()
    }

    #[test]
    fn rows_from_the_end_reversed_and_transposed() {
        let t = table(&["A", "B"], &[&["1", "x"], &["2", "y"], &["3", "z"]]);
        let col = |v: Vec<Vec<String>>| v[1..].iter().map(|r| r[0].clone()).collect::<String>();
        assert_eq!(col(run(r#"{"op":"keepBottom","count":2}"#, &t)), "23");
        assert_eq!(col(run(r#"{"op":"keepBottom","count":9}"#, &t)), "123");
        assert_eq!(col(run(r#"{"op":"removeBottom","count":2}"#, &t)), "1");
        assert_eq!(col(run(r#"{"op":"removeBottom","count":9}"#, &t)), "");
        assert_eq!(col(run(r#"{"op":"reverseRows"}"#, &t)), "321");
        assert_eq!(
            run(r#"{"op":"transpose"}"#, &t),
            [
                ["Column1", "Column2", "Column3"],
                ["1", "2", "3"],
                ["x", "y", "z"]
            ]
        );
    }

    #[test]
    fn fill_down_and_up() {
        let t = table(&["A"], &[&[""], &["x"], &[""], &["y"], &[""]]);
        let col = |v: Vec<Vec<String>>| v[1..].iter().map(|r| r[0].clone()).collect::<Vec<_>>();
        assert_eq!(
            col(run(r#"{"op":"fill","columns":["A"]}"#, &t)),
            ["", "x", "x", "y", "y"]
        );
        assert_eq!(
            col(run(r#"{"op":"fill","columns":["A"],"up":true}"#, &t)),
            ["x", "x", "y", "y", ""]
        );
    }

    #[test]
    fn pivot_is_the_opposite_of_unpivot() {
        let t = table(
            &["Region", "Month", "Qty"],
            &[
                &["N", "Jan", "1"],
                &["S", "Jan", "2"],
                &["N", "Feb", "3"],
                &["N", "Jan", "4"],
                &["S", "", "9"],
            ],
        );
        let json = r#"{"op":"pivot","column":"Month","value":"Qty"}"#;
        assert_eq!(
            run(json, &t),
            [["Region", "Jan", "Feb"], ["N", "5", "3"], ["S", "2", ""]]
        );
        let json = r#"{"op":"pivot","column":"Month","value":"Qty","aggregate":"count"}"#;
        assert_eq!(run(json, &t)[1], ["N", "2", "1"]);
        assert!(fails(r#"{"op":"pivot","column":"Qty","value":"Qty"}"#, &t));
        assert!(fails(
            r#"{"op":"pivot","column":"Month","value":"Qty","aggregate":"x"}"#,
            &t
        ));
    }

    #[test]
    fn text_steps() {
        let t = table(&["A", "B"], &[&["  đặng văn-AN ", "x@y.z@w"], &["", "abc"]]);
        let a = |how: &str| {
            run(
                &format!(r#"{{"op":"transformText","columns":["A"],"how":"{how}"}}"#),
                &t,
            )[1][0]
                .clone()
        };
        assert_eq!(a("trim"), "đặng văn-AN");
        assert_eq!(a("upper"), "  ĐẶNG VĂN-AN ");
        assert_eq!(a("proper"), "  Đặng Văn-An ");
        let b = |rest: &str| {
            let v = run(
                &format!(r#"{{"op":"extractText","column":"B",{rest}}}"#),
                &t,
            );
            (v[1][1].clone(), v[2][1].clone())
        };
        assert_eq!(b(r#""how":"first","count":2"#), ("x@".into(), "ab".into()));
        assert_eq!(b(r#""how":"last","count":2"#), ("@w".into(), "bc".into()));
        assert_eq!(
            b(r#""how":"range","start":2,"count":2"#),
            ("@y".into(), "bc".into())
        );
        assert_eq!(
            b(r#""how":"before","delimiter":"@""#),
            ("x".into(), "abc".into())
        );
        assert_eq!(
            b(r#""how":"after","delimiter":"@""#),
            ("y.z@w".into(), String::new())
        );
        assert_eq!(
            b(r#""how":"afterLast","delimiter":"@""#),
            ("w".into(), String::new())
        );
        assert_eq!(b(r#""how":"length""#), ("7".into(), "3".into()));
        // A new column goes right after its source.
        let v = run(
            r#"{"op":"extractText","column":"A","how":"length","name":"N"}"#,
            &t,
        );
        assert_eq!(v[0], ["A", "N", "B"]);
        assert_eq!(v[1][1], "14");
        assert!(fails(
            r#"{"op":"extractText","column":"B","how":"after"}"#,
            &t
        ));
        let v = run(
            r#"{"op":"mergeColumns","columns":["B","A"],"separator":"|","name":"A"}"#,
            &t,
        );
        assert_eq!(v[0], ["A"]);
        assert_eq!(v[2], ["abc|"]);
    }

    #[test]
    fn numbers_dates_and_errors() {
        // 45351 = 2024-02-29, a Thursday.
        let t = table(
            &["N", "D"],
            &[&["1.005", "45351.75"], &["-2.5", "#N/A"], &["15", ""]],
        );
        let n = |d: i32| {
            let v = run(
                &format!(r#"{{"op":"round","columns":["N"],"digits":{d}}}"#),
                &t,
            );
            v[1..].iter().map(|r| r[0].clone()).collect::<Vec<_>>()
        };
        assert_eq!(n(2), ["1.01", "-2.5", "15"]);
        assert_eq!(n(0), ["1", "-3", "15"]);
        assert_eq!(n(-1), ["0", "0", "20"]);
        let d = |p: &str| {
            run(
                &format!(r#"{{"op":"datePart","column":"D","part":"{p}"}}"#),
                &t,
            )[1][1]
                .clone()
        };
        let parts = ["year", "quarter", "month", "day", "weekday", "time"].map(d);
        assert_eq!(parts, ["2024", "1", "2", "29", "4", "0.75"]);
        assert_eq!(d("monthStart"), "2024-02-01");
        assert_eq!(run(r#"{"op":"removeErrors"}"#, &t).len(), 3);
        let v = run(r#"{"op":"replaceErrors","columns":["D"],"value":"0"}"#, &t);
        assert_eq!(v[2][1], "0");
        let v = run(
            r#"{"op":"indexColumn","name":"No","start":10,"step":-5}"#,
            &t,
        );
        assert_eq!([&v[1][2], &v[3][2]], ["10", "0"]);
        let v = run(r#"{"op":"duplicateColumn","column":"N","name":"N2"}"#, &t);
        assert_eq!(v[1][2], "1.005");
        assert!(fails(
            r#"{"op":"duplicateColumn","column":"N","name":"d"}"#,
            &t
        ));
    }
}
