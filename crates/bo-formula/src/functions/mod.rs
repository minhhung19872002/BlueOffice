//! Built-in function registry (ECMA-376 Part 1, §18.17.7 predefined function definitions).

// Every built-in shares the registry signature `fn(&mut Ctx, &[Value]) -> R`,
// so infallible functions still return `Result` and take `&mut Ctx`.
#![allow(clippy::unnecessary_wraps, clippy::trivially_copy_pass_by_ref)]

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::ast::Expr;
use crate::eval::{array_cells, Ctx, R};
use crate::value::{ErrorKind, Value};

mod bonds;
mod cube;
mod database;
mod datetime;
pub(crate) mod distributions;
pub(crate) mod engineering;
mod financial;
mod info;
mod logical;
pub(crate) mod lookup;
mod lookup_more;
mod math;
mod math_more;
pub(crate) mod regression;
pub use regression::linear_fit;
pub(crate) mod stats;
mod text;
mod text_more;
mod web;
mod xpath;

/// Which arguments are scalar (array arguments in those positions are broadcast).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Lift {
    /// No broadcasting; the function handles arrays/references itself.
    None,
    /// Every argument is scalar.
    All,
    /// Bit `i` set → argument `i` is scalar.
    Mask(u32),
}

impl Lift {
    pub(crate) fn is_scalar(self, i: usize) -> bool {
        match self {
            Lift::None => false,
            Lift::All => true,
            // Criteria come in pairs with their ranges: the last two bits go on.
            Lift::Mask(m) => m & (1 << if i < 32 { i } else { 30 + i % 2 }) != 0,
        }
    }
}

/// Eager function: receives evaluated arguments (references not dereferenced).
pub(crate) type EagerFn = fn(&mut Ctx, &[Value]) -> R;
/// Lazy function: receives unevaluated argument expressions.
pub(crate) type LazyFn = fn(&mut Ctx, &[Expr]) -> R;

#[derive(Clone, Copy)]
pub(crate) enum FnKind {
    Eager(EagerFn, Lift),
    Lazy(LazyFn),
}

/// A built-in function definition.
#[derive(Clone, Copy)]
pub(crate) struct FnSpec {
    pub name: &'static str,
    pub min: usize,
    pub max: usize,
    pub kind: FnKind,
    pub volatile: bool,
    /// The arguments for one value take no range of several cells ([`crate::intersect::exact`]).
    pub exact: bool,
}

/// Maximum argument count for variadic functions.
pub(crate) const VAR: usize = 255;

/// Eager function without broadcasting.
pub(crate) const fn f(name: &'static str, min: usize, max: usize, func: EagerFn) -> FnSpec {
    FnSpec {
        name,
        min,
        max,
        kind: FnKind::Eager(func, Lift::None),
        volatile: false,
        exact: false,
    }
}

/// Eager function whose arguments are all scalar (broadcast over arrays).
pub(crate) const fn s(name: &'static str, min: usize, max: usize, func: EagerFn) -> FnSpec {
    FnSpec {
        name,
        min,
        max,
        kind: FnKind::Eager(func, Lift::All),
        volatile: false,
        exact: false,
    }
}

/// Eager function with a scalar-argument mask.
pub(crate) const fn m(
    name: &'static str,
    min: usize,
    max: usize,
    mask: u32,
    func: EagerFn,
) -> FnSpec {
    FnSpec {
        name,
        min,
        max,
        kind: FnKind::Eager(func, Lift::Mask(mask)),
        volatile: false,
        exact: false,
    }
}

/// Lazy function.
pub(crate) const fn l(name: &'static str, min: usize, max: usize, func: LazyFn) -> FnSpec {
    FnSpec {
        name,
        min,
        max,
        kind: FnKind::Lazy(func),
        volatile: false,
        exact: false,
    }
}

impl FnSpec {
    /// Mark as volatile (always recalculated).
    pub(crate) const fn volatile(mut self) -> Self {
        self.volatile = true;
        self
    }
}

fn registry() -> &'static HashMap<&'static str, FnSpec> {
    static REG: OnceLock<HashMap<&'static str, FnSpec>> = OnceLock::new();
    REG.get_or_init(|| {
        let mut map = HashMap::new();
        for group in [
            math::FUNCTIONS,
            logical::FUNCTIONS,
            lookup::FUNCTIONS,
            text::FUNCTIONS,
            datetime::FUNCTIONS,
            stats::FUNCTIONS,
            financial::FUNCTIONS,
            info::FUNCTIONS,
            engineering::FUNCTIONS,
            distributions::FUNCTIONS,
            regression::FUNCTIONS,
            bonds::FUNCTIONS,
            database::FUNCTIONS,
            text_more::FUNCTIONS,
            math_more::FUNCTIONS,
            cube::FUNCTIONS,
            lookup_more::FUNCTIONS,
            web::FUNCTIONS,
        ] {
            for spec in group {
                let mut spec = *spec;
                spec.exact = crate::intersect::exact(spec.name);
                map.insert(spec.name, spec);
            }
        }
        map
    })
}

/// Look up a built-in function by upper-case name.
pub(crate) fn lookup(name: &str) -> Option<FnSpec> {
    registry().get(name).copied()
}

/// Names of all built-in functions, sorted.
pub fn function_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = registry().keys().copied().collect();
    v.sort_unstable();
    v
}

/// Whether a built-in function is volatile (`NOW`, `RAND`, `OFFSET`, ...).
pub fn is_volatile_function(name: &str) -> bool {
    lookup(&name.to_uppercase()).is_some_and(|s| s.volatile)
}

/// Whether formula `text` may call a volatile function: every word before a `(` is looked at,
/// without parsing. A call written inside a text constant counts too.
pub fn calls_volatile(text: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    text.match_indices('(').any(|(i, _)| {
        let before = text[..i].trim_end();
        let start = before.trim_end_matches(word).len();
        let name = &before[start..];
        // Storage prefixes: `_xlfn.RANDARRAY`, `_xlfn._xlws.FILTER`.
        let name = name
            .rsplit_once("_xl")
            .map_or(name, |(_, n)| n.split_once('.').map_or(n, |(_, name)| name));
        !name.is_empty() && is_volatile_function(name)
    })
}

// ------------------------------------------------------------ shared helpers

/// Optional numeric argument: missing/empty → `default`.
pub(crate) fn opt_num(ctx: &Ctx, args: &[Value], i: usize, default: f64) -> Result<f64, ErrorKind> {
    match args.get(i) {
        None | Some(Value::Empty) => Ok(default),
        Some(v) => ctx.num(v),
    }
}

/// Optional boolean argument.
pub(crate) fn opt_bool(
    ctx: &Ctx,
    args: &[Value],
    i: usize,
    default: bool,
) -> Result<bool, ErrorKind> {
    match args.get(i) {
        None | Some(Value::Empty) => Ok(default),
        Some(v) => ctx.boolean(v),
    }
}

/// Optional text argument.
pub(crate) fn opt_text(
    ctx: &Ctx,
    args: &[Value],
    i: usize,
    default: &str,
) -> Result<String, ErrorKind> {
    match args.get(i) {
        None | Some(Value::Empty) => Ok(default.to_owned()),
        Some(v) => ctx.text(v),
    }
}

/// How numbers are gathered from aggregate arguments.
#[allow(clippy::struct_excessive_bools)] // independent option flags
#[derive(Clone, Copy, Default)]
pub(crate) struct Gather {
    /// "A" functions: text in ranges counts as 0, booleans as 1/0.
    pub a_mode: bool,
    /// Skip error values instead of propagating them.
    pub skip_errors: bool,
    /// Skip hidden rows.
    pub skip_hidden: bool,
    /// Skip rows hidden by a filter (`SUBTOTAL` with any function number).
    pub skip_filtered: bool,
    /// Skip cells holding `SUBTOTAL`/`AGGREGATE` formulas.
    pub skip_nested: bool,
}

/// Collect numbers from aggregate arguments (`SUM`, `AVERAGE`, `MAX`, ...).
///
/// Values from references/arrays: numbers only (text/booleans/blank ignored)
/// unless `a_mode`. Direct arguments: coerced, non-numeric text → `#VALUE!`.
pub(crate) fn gather(ctx: &Ctx, args: &[Value], opt: Gather) -> Result<Vec<f64>, ErrorKind> {
    let mut out = Vec::new();
    let mut err: Option<ErrorKind> = None;
    let mut push = |v: &Value, in_range: bool| {
        if err.is_some() {
            return;
        }
        match v {
            Value::Number(n) => out.push(*n),
            Value::Error(e) => {
                if !opt.skip_errors {
                    err = Some(*e);
                }
            }
            Value::Bool(b) => {
                if !in_range || opt.a_mode {
                    out.push(if *b { 1.0 } else { 0.0 });
                }
            }
            Value::Text(s) => {
                if in_range {
                    if opt.a_mode {
                        out.push(0.0);
                    }
                } else {
                    match crate::value::text_to_number(s, ctx.date_system) {
                        Some(n) => out.push(n),
                        None => err = Some(ErrorKind::Value),
                    }
                }
            }
            Value::Empty if !in_range => {
                out.push(0.0);
            }
            _ => {}
        }
    };
    for a in args {
        match a {
            Value::Ref(_) | Value::Refs(_)
                if opt.skip_hidden || opt.skip_nested || opt.skip_filtered =>
            {
                let areas: Vec<crate::value::Area> = match a {
                    Value::Ref(x) => vec![*x],
                    Value::Refs(l) => l.as_ref().clone(),
                    _ => Vec::new(),
                };
                for area in &areas {
                    ctx.for_each_area(area, &mut |r, c, v| {
                        if opt.skip_hidden && ctx.provider.is_row_hidden(area.sheet, r) {
                            return;
                        }
                        if opt.skip_filtered && ctx.provider.is_row_filtered(area.sheet, r) {
                            return;
                        }
                        if opt.skip_nested && is_nested_subtotal(ctx, area.sheet, r, c) {
                            return;
                        }
                        push(&v, true);
                    });
                }
            }
            _ => ctx.for_each_filled(a, &mut push),
        }
    }
    match err {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

fn is_nested_subtotal(ctx: &Ctx, sheet: usize, r: u32, c: u32) -> bool {
    ctx.provider.cell_formula(sheet, r, c).is_some_and(|f| {
        let u = f.to_uppercase();
        u.contains("SUBTOTAL(") || u.contains("AGGREGATE(")
    })
}

/// Collect numbers with default options.
pub(crate) fn numbers(ctx: &Ctx, args: &[Value]) -> Result<Vec<f64>, ErrorKind> {
    gather(ctx, args, Gather::default())
}

/// All values of an argument (reference, array or scalar) in row-major order; `#NUM!` for
/// more of them than an array may have.
pub(crate) fn flatten(ctx: &Ctx, v: &Value) -> Result<Vec<Value>, ErrorKind> {
    array_cells(cell_count(ctx, v), 1)?;
    let mut out = Vec::new();
    ctx.for_each_value(v, &mut |x, _| out.push(x.clone()));
    Ok(out)
}

/// Number of values of an argument (reference, array or scalar).
pub(crate) fn cell_count(ctx: &Ctx, v: &Value) -> usize {
    if let Value::Refs(list) = v {
        return list.iter().map(|a| ctx.clip(a).size() as usize).sum();
    }
    let (rows, cols) = shape(ctx, v);
    rows.saturating_mul(cols)
}

/// Shape (rows, cols) of an argument.
pub(crate) fn shape(ctx: &Ctx, v: &Value) -> (usize, usize) {
    match v {
        Value::Ref(a) => {
            let a = ctx.clip(a);
            (a.rows() as usize, a.cols() as usize)
        }
        Value::Array(a) => (a.rows(), a.cols()),
        _ => (1, 1),
    }
}

/// Numbers from a range for paired statistics: keeps positions, `None` for non-numbers.
pub(crate) fn numeric_cells(ctx: &Ctx, v: &Value) -> Result<Vec<Option<f64>>, ErrorKind> {
    let mut out = Vec::new();
    for x in flatten(ctx, v)? {
        match x {
            Value::Number(n) => out.push(Some(n)),
            Value::Error(e) => return Err(e),
            _ => out.push(None),
        }
    }
    Ok(out)
}

/// Return a number value, mapping non-finite results to `#NUM!`.
pub(crate) fn num(n: f64) -> R {
    if n.is_finite() {
        Ok(Value::number(n))
    } else {
        Err(ErrorKind::Num)
    }
}

#[cfg(test)]
mod tests {
    use super::calls_volatile;

    #[test]
    fn volatile_calls_are_seen_without_parsing() {
        for f in [
            "NOW()",
            "1+today ( )",
            "SUM(A1,OFFSET(B1,1,0))",
            "_xlfn.RANDARRAY(2)",
            "-(INDIRECT(\"A1\"))",
        ] {
            assert!(calls_volatile(f), "{f}");
        }
        for f in [
            "A1*2",
            "SUM(A1:A3)",
            "(A1+B1)*2",
            "MYNOW()",
            "_xlfn._xlws.FILTER(A1:A3,B1:B3)",
            "NOW",
            "",
        ] {
            assert!(!calls_volatile(f), "{f}");
        }
    }
}
