//! Cube functions (ECMA-376 Part 1, §18.17.7 CUBEMEMBER, CUBEVALUE, CUBESET, CUBESETCOUNT,
//! CUBERANKEDMEMBER) over a [`CubeSource`]: the data model of the workbook, under the
//! connection name `ThisWorkbookDataModel`. A cell with a member or a set shows its caption;
//! a cube function given a reference to such a cell reads the member or set itself, which
//! [`CubeCells`] keeps by cell. Without a source, or with another connection, `#NAME?`.

use std::sync::Arc;

use super::{f, FnSpec, VAR};
use crate::eval::{Ctx, R};
use crate::provider::{CubeCells, CubeMember};
use crate::value::{ErrorKind, Value};

/// The connection of the workbook's own data model.
const MODEL: &str = "ThisWorkbookDataModel";

/// Most cells of a reference read as members.
const MAX_CELLS: usize = 100_000;

pub(super) const FUNCTIONS: &[FnSpec] = &[
    f("CUBEMEMBER", 2, 3, cubemember).volatile(),
    f("CUBEVALUE", 1, VAR, cubevalue).volatile(),
    f("CUBESET", 2, 5, cubeset).volatile(),
    f("CUBESETCOUNT", 1, 1, cubesetcount).volatile(),
    f("CUBERANKEDMEMBER", 3, 4, cuberankedmember).volatile(),
];

fn connection(ctx: &Ctx, v: &Value) -> Result<Arc<CubeCells>, ErrorKind> {
    let v = ctx.scalar(v);
    if let Value::Error(e) = v {
        return Err(e);
    }
    let name = ctx.text(&v)?;
    let cube = ctx.provider.cube().ok_or(ErrorKind::Name)?;
    if name.trim().eq_ignore_ascii_case(MODEL) {
        Ok(cube)
    } else {
        Err(ErrorKind::Name)
    }
}

/// The members argument `v` stands for: those of the cube cells it refers to, else the
/// expressions its texts are.
fn members(ctx: &Ctx, cube: &CubeCells, v: &Value) -> Result<Vec<String>, ErrorKind> {
    let areas = match v {
        Value::Ref(a) => vec![*a],
        Value::Refs(l) => l.to_vec(),
        Value::Array(a) => {
            let mut out = Vec::new();
            for r in 0..a.rows() {
                for c in 0..a.cols() {
                    match a.get(r, c) {
                        Value::Error(e) => return Err(*e),
                        Value::Empty => {}
                        v => out.push(ctx.text(v)?),
                    }
                }
            }
            return Ok(out);
        }
        Value::Error(e) => return Err(*e),
        Value::Empty => return Ok(Vec::new()),
        v => return Ok(vec![ctx.text(v)?]),
    };
    let mut out = Vec::new();
    for a in areas {
        let cells = u64::from(a.r2 - a.r1 + 1) * u64::from(a.c2 - a.c1 + 1);
        if cells > MAX_CELLS as u64 {
            return Err(ErrorKind::Value);
        }
        for r in a.r1..=a.r2 {
            for c in a.c1..=a.c2 {
                let shown = match ctx.provider.cell_value(a.sheet, r, c) {
                    Value::Error(e) => return Err(e),
                    Value::Empty => String::new(),
                    v => ctx.text(&v)?,
                };
                if let Some(known) = cube.at((a.sheet, r, c), &shown) {
                    out.extend(known.iter().map(|m| m.expression.clone()));
                } else if !shown.is_empty() {
                    out.push(shown);
                }
            }
        }
    }
    Ok(out)
}

/// An optional text argument.
fn caption(ctx: &Ctx, v: Option<&Value>) -> Result<Option<String>, ErrorKind> {
    match v.map(|v| ctx.scalar(v)) {
        None | Some(Value::Empty) => Ok(None),
        Some(Value::Error(e)) => Err(e),
        Some(v) => ctx.text(&v).map(Some),
    }
}

/// Shows `text` for `members` in the cell of the formula.
fn shown(ctx: &Ctx, cube: &CubeCells, text: String, members: Vec<CubeMember>) -> R {
    cube.put((ctx.sheet, ctx.row, ctx.col), text.clone(), members);
    Ok(Value::Text(text))
}

/// `CUBEMEMBER(connection, member_expression, [caption])`: `#N/A` for a member that is not
/// in the cube. Several members make a tuple, which shows the caption of the last.
fn cubemember(ctx: &mut Ctx, args: &[Value]) -> R {
    let cube = connection(ctx, &args[0])?;
    let parts = members(ctx, &cube, &args[1])?;
    let member = cube.source.member(&parts)?;
    let text = caption(ctx, args.get(2))?.unwrap_or_else(|| member.caption.clone());
    shown(ctx, &cube, text, vec![member])
}

/// `CUBEVALUE(connection, [member_expression1], …)`: the value of the measure among the
/// members where the others meet; an empty text where there is none.
fn cubevalue(ctx: &mut Ctx, args: &[Value]) -> R {
    let cube = connection(ctx, &args[0])?;
    let mut slices = Vec::with_capacity(args.len() - 1);
    for a in &args[1..] {
        let of = members(ctx, &cube, a)?;
        if !of.is_empty() {
            slices.push(of);
        }
    }
    match cube.source.value(&slices)? {
        Value::Empty => Ok(Value::Text(String::new())),
        Value::Error(e) => Err(e),
        v => Ok(v),
    }
}

/// The set of a set expression or of a reference to a set or to members.
fn set_of(ctx: &Ctx, cube: &CubeCells, v: &Value) -> Result<Vec<CubeMember>, ErrorKind> {
    let mut out = Vec::new();
    for e in members(ctx, cube, v)? {
        out.extend(cube.source.set(&e)?);
    }
    Ok(out)
}

/// `CUBESET(connection, set_expression, [caption], [sort_order], [sort_by])`; order 0 as the
/// set is, 1 / 2 by the value of `sort_by`, 3 / 4 by caption, 5 / 6 the natural order,
/// ascending / descending.
fn cubeset(ctx: &mut Ctx, args: &[Value]) -> R {
    let cube = connection(ctx, &args[0])?;
    let mut set = set_of(ctx, &cube, &args[1])?;
    let text = caption(ctx, args.get(2))?.unwrap_or_default();
    let order = match args.get(3) {
        None | Some(Value::Empty) => 0.0,
        Some(v) => ctx.num(v)?.trunc(),
    };
    match order as i64 {
        0 | 5 => {}
        6 => set.reverse(),
        n @ (1 | 2) => {
            let by = match args.get(4) {
                Some(v) => members(ctx, &cube, v)?,
                None => Vec::new(),
            };
            if by.is_empty() {
                return Err(ErrorKind::Value);
            }
            let mut keyed = Vec::with_capacity(set.len());
            for m in set {
                let v = (cube.source).value(&[vec![m.expression.clone()], by.clone()])?;
                let v = if let Value::Number(n) = v {
                    n
                } else {
                    f64::NEG_INFINITY
                };
                keyed.push((v, m));
            }
            keyed.sort_by(|a, b| {
                let up = a.0.total_cmp(&b.0);
                if n == 1 {
                    up
                } else {
                    up.reverse()
                }
            });
            set = keyed.into_iter().map(|(_, m)| m).collect();
        }
        n @ (3 | 4) => {
            set.sort_by_cached_key(|m| m.caption.to_lowercase());
            if n == 4 {
                set.reverse();
            }
        }
        _ => return Err(ErrorKind::Value),
    }
    shown(ctx, &cube, text, set)
}

/// `CUBESETCOUNT(set)`.
fn cubesetcount(ctx: &mut Ctx, args: &[Value]) -> R {
    let cube = ctx.provider.cube().ok_or(ErrorKind::Name)?;
    Ok(Value::Number(set_of(ctx, &cube, &args[0])?.len() as f64))
}

/// `CUBERANKEDMEMBER(connection, set_expression, rank, [caption])`: `#N/A` past the end.
fn cuberankedmember(ctx: &mut Ctx, args: &[Value]) -> R {
    let cube = connection(ctx, &args[0])?;
    let rank = ctx.num(&args[2])?.trunc();
    if rank < 1.0 {
        return Err(ErrorKind::Value);
    }
    let member = set_of(ctx, &cube, &args[1])?
        .into_iter()
        .nth(rank as usize - 1)
        .ok_or(ErrorKind::NA)?;
    let text = caption(ctx, args.get(3))?.unwrap_or_else(|| member.caption.clone());
    shown(ctx, &cube, text, vec![member])
}
