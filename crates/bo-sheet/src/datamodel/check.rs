//! Checks an expression against the model before it is stored: names, argument counts, and
//! what each part is used as (a column where no row is current, a table where a value is
//! expected, …). Every problem names the characters it is about, so that the editor can point
//! at them.

use super::expr::{parse_spanned, Expr, NameSpan, FUNCTIONS};
use super::ModelData;

/// A problem found by [`check`]: message and character range (0-based, in `char`s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    /// What is wrong.
    pub message: String,
    /// First character.
    pub start: usize,
    /// One past the last character.
    pub end: usize,
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (at {})", self.message, self.start + 1)
    }
}

/// What an expression is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A measure (filter context).
    Measure,
    /// A calculated column of the given table (row context).
    Column(usize),
}

struct Checker<'a> {
    md: &'a ModelData,
    self_measure: Option<&'a str>,
    /// Positions of the names, in the order they are visited (as [`parse_spanned`] lists them).
    spans: &'a [NameSpan],
    next: usize,
}

type Done<T = ()> = Result<T, CheckError>;

fn at<T>(range: (usize, usize), message: impl Into<String>) -> Done<T> {
    Err(CheckError {
        message: message.into(),
        start: range.0,
        end: range.1,
    })
}

impl Checker<'_> {
    fn span(&mut self) -> NameSpan {
        let s = self.spans.get(self.next).cloned().unwrap_or_default();
        self.next += 1;
        s
    }

    fn table_name(&self, name: &str, range: (usize, usize)) -> Done<usize> {
        self.md
            .table(name)
            .map_or_else(|| at(range, format!("unknown table {name}")), Ok)
    }

    /// `Table[Column]` where a column is named, not read; anything else is an error at `arg`.
    fn column(&mut self, e: &Expr, arg: (usize, usize)) -> Done<(usize, usize)> {
        let Expr::Col { table, column } = e else {
            return at(arg, "expected a column, for example Table[Column]");
        };
        let s = self.span();
        let t = self.table_name(table, s.name)?;
        match self.md.tables[t].column(column) {
            Some(c) => Ok((t, c)),
            None => at(s.column, format!("unknown column {table}[{column}]")),
        }
    }

    /// The span of a call after its name and argument count were checked.
    fn call(&mut self, name: &str, args: &[Expr]) -> Done<NameSpan> {
        let s = self.span();
        match FUNCTIONS.iter().find(|(f, _, _)| *f == name) {
            None => at(s.name, format!("unknown function {name}")),
            Some((_, lo, hi)) if args.len() < *lo || args.len() > *hi => {
                at(s.all, format!("wrong number of arguments for {name}"))
            }
            Some(_) => Ok(s),
        }
    }

    /// `e` as a value, with the current rows of tables `rows` (innermost last).
    fn value(&mut self, e: &Expr, rows: &[usize]) -> Done {
        match e {
            Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) => Ok(()),
            Expr::Neg(a) => self.value(a, rows),
            Expr::Bin(_, a, b) => {
                self.value(a, rows)?;
                self.value(b, rows)
            }
            Expr::Col { table, column } => {
                let all = self.spans.get(self.next).map_or((0, 0), |s| s.all);
                let (t, _) = self.column(e, all)?;
                if rows.contains(&t) {
                    return Ok(());
                }
                at(
                    all,
                    format!("{table}[{column}] has many values here: aggregate it, for example SUM({table}[{column}])"),
                )
            }
            Expr::Table(name) => {
                let s = self.span();
                self.table_name(name, s.name)?;
                at(
                    s.all,
                    format!("{name} is a table, a value is expected here"),
                )
            }
            Expr::Bracket(name) => {
                let s = self.span();
                self.bracket(name, rows, s.all)
            }
            Expr::Call(name, args) => self.function(name, args, rows),
        }
    }

    fn bracket(&self, name: &str, rows: &[usize], range: (usize, usize)) -> Done {
        if let Some(me) = self.self_measure {
            if self.reaches(name, me) {
                return at(range, format!("measure [{me}] refers to itself"));
            }
        }
        let column = (rows.last()).is_some_and(|t| self.md.tables[*t].column(name).is_some());
        if self.md.def.measure(name).is_none() && !column {
            return at(range, format!("unknown measure or column [{name}]"));
        }
        Ok(())
    }

    /// Measure `from` is measure `to`, or uses it through other measures.
    fn reaches(&self, from: &str, to: &str) -> bool {
        let to = to.to_lowercase();
        let mut seen: Vec<String> = Vec::new();
        let mut todo = vec![from.to_lowercase()];
        while let Some(n) = todo.pop() {
            if n == to {
                return true;
            }
            if seen.contains(&n) {
                continue;
            }
            if let Some(Ok(x)) = self
                .md
                .def
                .measure(&n)
                .and_then(|mi| self.md.measures.get(mi))
            {
                todo.extend(x.brackets().iter().map(|s| s.to_lowercase()));
            }
            seen.push(n);
        }
        false
    }

    fn function(&mut self, name: &str, args: &[Expr], rows: &[usize]) -> Done {
        let s = self.call(name, args)?;
        let arg = |i: usize| s.args.get(i).copied().unwrap_or(s.all);
        match name {
            "SUM" | "AVERAGE" | "MIN" | "MAX" | "COUNT" | "COUNTA" | "DISTINCTCOUNT" => {
                self.column(&args[0], arg(0)).map(|_| ())
            }
            "COUNTROWS" => self.table(&args[0], arg(0), rows).map(|_| ()),
            "SUMX" | "AVERAGEX" | "MINX" | "MAXX" => {
                let t = self.table(&args[0], arg(0), rows)?;
                let mut inner = rows.to_vec();
                inner.push(t);
                self.value(&args[1], &inner)
            }
            "RELATED" => {
                let (u, _) = self.column(&args[0], arg(0))?;
                // `USERELATIONSHIP` may turn on any relationship.
                let every: Vec<usize> = (0..self.md.rels.len()).collect();
                let related =
                    |t: &usize| (self.md.reachable(*t, &every).iter()).any(|(x, _)| *x == u);
                if rows.is_empty() {
                    return at(
                        s.name,
                        "RELATED needs a current row (a calculated column, SUMX, FILTER, …)",
                    );
                }
                if rows.iter().any(related) {
                    return Ok(());
                }
                at(
                    arg(0),
                    format!(
                        "no relationship leads from {} to {}",
                        rows.last().map_or("", |t| &self.md.tables[*t].name),
                        self.md.tables[u].name
                    ),
                )
            }
            "CALCULATE" => {
                self.value(&args[0], &[])?;
                for (i, m) in args.iter().enumerate().skip(1) {
                    self.modifier(m, arg(i))?;
                }
                Ok(())
            }
            "FILTER" | "ALL" => at(
                s.name,
                format!("{name} gives a table, a value is expected here"),
            ),
            "USERELATIONSHIP" => at(s.name, "USERELATIONSHIP is an argument of CALCULATE"),
            _ => args.iter().try_for_each(|a| self.value(a, rows)),
        }
    }

    /// A filter argument of `CALCULATE`.
    fn modifier(&mut self, m: &Expr, range: (usize, usize)) -> Done {
        match m {
            Expr::Call(f, args) if f == "ALL" => {
                let s = self.call(f, args)?;
                let arg = s.args.first().copied().unwrap_or(s.all);
                if let Expr::Table(name) = &args[0] {
                    let s = self.span();
                    return self.table_name(name, s.name).map(|_| ());
                }
                self.column(&args[0], arg).map(|_| ())
            }
            Expr::Call(f, args) if f == "USERELATIONSHIP" => {
                let s = self.call(f, args)?;
                let arg = |i: usize| s.args.get(i).copied().unwrap_or(s.all);
                let a = self.column(&args[0], arg(0))?;
                let b = self.column(&args[1], arg(1))?;
                let known = (self.md.rels.iter().flatten())
                    .any(|r| (r.from, r.to) == (a, b) || (r.from, r.to) == (b, a));
                if known {
                    return Ok(());
                }
                at(s.all, "the model has no relationship between these columns")
            }
            Expr::Call(f, _) if f == "FILTER" => self.table(m, range, &[]).map(|_| ()),
            cond => {
                // A condition is tried on every row of the one table it names.
                let columns = cond.columns();
                let Some((first, _)) = columns.first() else {
                    // Names of a condition without columns are still worth reporting first.
                    self.value(cond, &[])?;
                    return at(
                        range,
                        "a condition needs a column, for example Table[Column] = 1",
                    );
                };
                let t = self.md.table(first);
                if let Some(t) = t {
                    if let Some((other, _)) =
                        (columns.iter()).find(|(n, _)| self.md.table(n).is_some_and(|x| x != t))
                    {
                        return at(
                            range,
                            format!("a condition uses the columns of one table, not of {first} and {other}"),
                        );
                    }
                }
                self.value(cond, &t.into_iter().collect::<Vec<_>>())
            }
        }
    }

    /// `e` as a table expression; returns the table.
    fn table(&mut self, e: &Expr, range: (usize, usize), rows: &[usize]) -> Done<usize> {
        match e {
            Expr::Table(name) => {
                let s = self.span();
                self.table_name(name, s.name)
            }
            Expr::Call(f, args) if f == "ALL" => {
                let s = self.call(f, args)?;
                let Expr::Table(name) = &args[0] else {
                    return at(s.args.first().copied().unwrap_or(s.all), "expected a table");
                };
                let s = self.span();
                self.table_name(name, s.name)
            }
            Expr::Call(f, args) if f == "FILTER" => {
                let s = self.call(f, args)?;
                let t = self.table(&args[0], s.args.first().copied().unwrap_or(s.all), rows)?;
                let mut inner = rows.to_vec();
                inner.push(t);
                self.value(&args[1], &inner)?;
                Ok(t)
            }
            _ => at(range, "expected a table"),
        }
    }
}

/// Check `src` against the model: syntax, tables, columns, functions and their arguments,
/// measures (a measure may not use itself, `self_measure`).
///
/// # Errors
/// The first problem, with the characters it is about.
pub fn check(
    md: &ModelData,
    src: &str,
    kind: Kind,
    self_measure: Option<&str>,
) -> Result<Expr, CheckError> {
    let (e, spans) = parse_spanned(src).map_err(|p| CheckError {
        message: p.message,
        start: p.start,
        end: p.end,
    })?;
    let rows: Vec<usize> = match kind {
        Kind::Measure => Vec::new(),
        Kind::Column(t) => vec![t],
    };
    Checker {
        md,
        self_measure,
        spans: &spans,
        next: 0,
    }
    .value(&e, &rows)?;
    Ok(e)
}
