//! One formula filled over many cells (a shared formula, ECMA-376 Part 1, §18.3.1.40): the text of
//! each copy is put together from pieces, without a tree of its own.

use crate::ast::Expr;
use crate::format::{format, format_reference, format_spans};
use crate::reference::{RefKind, Reference, MAX_COLS, MAX_ROWS};
use crate::shift::offset_relative;

/// A row or column number of a relative reference, with the text before it.
struct Place {
    before: String,
    at: u32,
    column: bool,
}

/// A formula whose copies are wanted as text.
pub struct FilledFormula {
    expr: Expr,
    places: Vec<Place>,
    /// The text after the last place.
    rest: String,
    len: usize,
}

impl FilledFormula {
    /// The formula `expr` of the first cell.
    #[must_use]
    pub fn new(expr: Expr) -> Self {
        let (full, spans) = format_spans(&expr);
        let (mut places, mut text) = (Vec::new(), String::new());
        let (mut node, mut done) = (0, 0);
        let mut put = |text: &mut String, at: u32, fixed: bool, column: bool| {
            if fixed {
                text.push('$');
                push(text, at, column);
            } else {
                let before = std::mem::take(text);
                places.push(Place { before, at, column });
            }
        };
        expr.walk(&mut |e| {
            let span = spans.get(node).copied();
            node += 1;
            let (Expr::Ref(r), Some((_, end))) = (e, span) else {
                return;
            };
            let own = format_reference(
                &Reference {
                    sheet: None,
                    kind: r.kind,
                },
                &crate::parser::ParseOptions::default(),
            );
            text.push_str(&full[done..end - own.len()]);
            done = end;
            match r.kind {
                RefKind::Cell(a) => {
                    put(&mut text, a.col, a.col_abs, true);
                    put(&mut text, a.row, a.row_abs, false);
                }
                RefKind::Range(a, b) => {
                    put(&mut text, a.col, a.col_abs, true);
                    put(&mut text, a.row, a.row_abs, false);
                    text.push(':');
                    put(&mut text, b.col, b.col_abs, true);
                    put(&mut text, b.row, b.row_abs, false);
                }
                RefKind::Rows {
                    first,
                    last,
                    first_abs,
                    last_abs,
                } => {
                    put(&mut text, first, first_abs, false);
                    text.push(':');
                    put(&mut text, last, last_abs, false);
                }
                RefKind::Cols {
                    first,
                    last,
                    first_abs,
                    last_abs,
                } => {
                    put(&mut text, first, first_abs, true);
                    text.push(':');
                    put(&mut text, last, last_abs, true);
                }
            }
        });
        text.push_str(&full[done..]);
        Self {
            len: full.len() + 2 * places.len(),
            expr,
            places,
            rest: text,
        }
    }

    /// Whether the copy `rows` below and `columns` to the right reads other cells.
    #[must_use]
    pub fn moves(&self, rows: i64, columns: i64) -> bool {
        let by = |p: &Place| if p.column { columns } else { rows };
        self.places.iter().any(|p| by(p) != 0)
    }

    /// The text of the copy `rows` below and `columns` to the right:
    /// `format(&offset_relative(expr, rows, columns))`.
    #[must_use]
    pub fn text(&self, rows: i64, columns: i64) -> String {
        let mut out = String::with_capacity(self.len);
        for p in &self.places {
            let (by, max) = if p.column {
                (columns, MAX_COLS)
            } else {
                (rows, MAX_ROWS)
            };
            let Some(at) = u32::try_from(i64::from(p.at) + by)
                .ok()
                .filter(|v| *v < max)
            else {
                // Off the grid: the whole reference is `#REF!`.
                return format(&offset_relative(&self.expr, rows, columns));
            };
            out.push_str(&p.before);
            push(&mut out, at, p.column);
        }
        out.push_str(&self.rest);
        out
    }
}

/// Writes column letters or a row number (`at` from 0).
fn push(out: &mut String, at: u32, column: bool) {
    let (base, first) = if column { (26, b'A') } else { (10, b'0') };
    let mut buf = [0u8; 10];
    let (mut n, mut i) = (at + 1, buf.len());
    while n > 0 && i > 0 {
        if column {
            n -= 1;
        }
        i -= 1;
        buf[i] = first + (n % base) as u8;
        n /= base;
    }
    out.extend(buf[i..].iter().map(|b| char::from(*b)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_have_the_text_of_their_moved_tree() {
        for text in [
            "A1*2+$A$1",
            "SUM(B$1:B2)-$A2+Z9",
            "SUM('My sheet'!A1:C$3,Sheet2!Y:Z,3:$4,$A:B)*(1+-A1)%",
            "IF(A1=\"A1 $B$2\",{1,2;3,4},T[[#This Row],[c]])&XFD5",
            "LET(x,A1,x*2)+1.5E+20",
            "PI()",
        ] {
            let expr = crate::parse(text).unwrap();
            let filled = FilledFormula::new(expr.clone());
            for (r, c) in [
                (0, 0),
                (1, 0),
                (99, 25),
                (12_345, 700),
                (-1, 0),
                (0, 16_383),
            ] {
                assert_eq!(
                    filled.text(r, c),
                    format(&offset_relative(&expr, r, c)),
                    "{text} {r} {c}"
                );
            }
        }
    }
}
