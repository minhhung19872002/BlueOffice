//! Functions over whole columns and rows read the used cells only: after random edits, also far
//! below and to the right of them, they give what looking at every cell of the grid gives.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellError, CellRef, CellValue, Workbook, Worksheet};

const ROWS: u32 = 1_048_576;
const COLS: u32 = 16_384;

/// xorshift64*: the same edits on every machine.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33;
        u32::try_from(x % u64::from(n)).unwrap()
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(u32::try_from(list.len()).unwrap()) as usize]
    }
}

/// A column or a row of the first sheet, by the number of the cell in it.
struct Line<'a> {
    ws: &'a Worksheet,
    index: u32,
    column: bool,
}

impl Line<'_> {
    fn len(&self) -> u32 {
        if self.column {
            ROWS
        } else {
            COLS
        }
    }

    fn at(&self, i: u32) -> CellValue {
        let (r, c) = if self.column {
            (i, self.index)
        } else {
            (self.index, i)
        };
        let cell = self.ws.cell(r, c);
        cell.map_or(CellValue::Empty, |c| c.value.clone())
    }

    /// The numbers of the cells that are not blank.
    fn filled(&self) -> Vec<u32> {
        let mut out: Vec<u32> = (self.ws.cells.iter())
            .filter(|(at, c)| {
                let line = if self.column { at.1 } else { at.0 };
                line == self.index && c.value != CellValue::Empty
            })
            .map(|(at, _)| if self.column { at.0 } else { at.1 })
            .collect();
        out.sort_unstable();
        out
    }

    fn places(&self, is: impl Fn(&CellValue) -> bool) -> Vec<u32> {
        let filled = self.filled().into_iter();
        filled.filter(|i| is(&self.at(*i))).collect()
    }
}

fn text(v: &CellValue, is: impl Fn(&str) -> bool) -> bool {
    matches!(v, CellValue::Text(t) if is(&t.to_lowercase()))
}

fn positive(v: &CellValue) -> bool {
    matches!(v, CellValue::Number(n) if *n > 0.0)
}

/// The sum of `values` at the places; the first error there is the result.
fn sum(values: &Line, at: &[u32]) -> CellValue {
    let mut total = 0.0;
    for i in at {
        match values.at(*i) {
            CellValue::Number(n) => total += n,
            e @ CellValue::Error(_) => return e,
            _ => {}
        }
    }
    CellValue::Number(total)
}

fn count(n: usize) -> CellValue {
    CellValue::Number(f64::from(u32::try_from(n).unwrap()))
}

/// A place counted from 1.
fn place(i: Option<&u32>) -> CellValue {
    let none = CellValue::Error(CellError::NA);
    i.map_or(none, |i| CellValue::Number(f64::from(i + 1)))
}

/// What a formula shows for the value of a cell.
fn shown(v: CellValue) -> CellValue {
    match v {
        CellValue::Empty => CellValue::Number(0.0),
        v => v,
    }
}

/// Every formula over the keys `K`, the values `V` and further values `W`, and what it gives.
fn wanted(keys: &Line, values: &Line, more: &Line) -> Vec<(&'static str, CellValue)> {
    let len = keys.len() as usize;
    let is = |k: &'static str| keys.places(move |v| text(v, |t| t == k));
    let (k1, k3) = (is("k1"), is("k3"));
    let blank = |line: &Line, i: u32| line.at(i) == CellValue::Empty;
    let with_k = keys.places(|v| text(v, |t| t.starts_with('k')));
    let both_blank: Vec<u32> = (values.filled().into_iter())
        .filter(|i| blank(keys, *i) && blank(more, *i))
        .collect();
    let numbers = keys.places(|v| matches!(v, CellValue::Number(n) if *n == 7.0));
    let at_k3 = |none: CellValue| k3.first().map_or(none, |i| shown(values.at(*i)));
    let na = CellValue::Error(CellError::NA);
    let of = |list: &[u32], is: &dyn Fn(u32) -> bool| list.iter().filter(|i| is(**i)).count();
    let first_blank = (0..keys.len()).find(|i| blank(keys, *i));
    // The formulas of a column are one below the other, those of a row in the second column.
    let beside = |line: &Line, r: u32| shown(line.at(if line.column { r } else { 1 }));
    vec![
        ("SUMIF(K,\"k1\",V)", sum(values, &k1)),
        ("SUMIF(V,\">0\")", sum(values, &values.places(positive))),
        ("COUNTIF(K,\"\")", count(len - keys.filled().len())),
        ("COUNTIF(K,\"<>k1\")", count(len - k1.len())),
        ("COUNTIF(K,7)", count(numbers.len())),
        (
            "COUNTIFS(K,\"k*\",V,\">0\")",
            count(of(&with_k, &|i| positive(&values.at(i)))),
        ),
        (
            "COUNTIFS(K,\"\",V,\">0\")",
            count(of(&values.places(positive), &|i| blank(keys, i))),
        ),
        ("SUMIFS(V,K,\"\",W,\"\")", sum(values, &both_blank)),
        ("SUMIFS(V,K,\"k3\")", sum(values, &k3)),
        ("MATCH(\"k3\",K,0)", place(k3.first())),
        ("MATCH(\"K*\",K,0)", place(with_k.first())),
        ("XMATCH(\"k3\",K,0,-1)", place(k3.last())),
        ("INDEX(V,MATCH(\"k3\",K,0))", at_k3(na)),
        ("XLOOKUP(\"k3\",K,V,-1)", at_k3(CellValue::Number(-1.0))),
        ("INDEX(V,9000)", shown(values.at(8999))),
        // A blank value counts as 0 for the old function and as blank for the new one.
        ("MATCH(Z99,K,0)", CellValue::Error(CellError::NA)),
        ("XMATCH(Z99,K,0)", place(first_blank.as_ref())),
        ("@K", beside(keys, 17)),
        ("@V", beside(values, 18)),
        (
            "IF(ISERROR(@V),-2,1)",
            CellValue::Number(match beside(values, 19) {
                CellValue::Error(_) => -2.0,
                _ => 1.0,
            }),
        ),
    ]
}

fn book() -> SheetEngine {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Data".into();
    let mut sums = Worksheet::new("Sums");
    let ws = &wb.sheets[0];
    for (col, names) in [(0, ["B:B", "C:C", "D:D"]), (1, ["5:5", "6:6", "7:7"])] {
        let line = |i: u32| Line {
            ws,
            index: 1 + i + 3 * col,
            column: col == 0,
        };
        for (r, (f, _)) in (0..).zip(wanted(&line(0), &line(1), &line(2))) {
            let f = (f.replace("(K,", "(#0,"))
                .replace(",K,", ",#0,")
                .replace(",K)", ",#0)")
                .replace("(V,", "(#1,")
                .replace(",V,", ",#1,")
                .replace(",V)", ",#1)")
                .replace(",W,", ",#2,")
                .replace("@K", "@#0")
                .replace("@V", "@#1");
            let f = (0..3).fold(f, |f, i| {
                f.replace(&format!("#{i}"), &format!("Data!{}", names[i]))
            });
            sums.cells
                .insert((r, col), Cell::default().with_formula(&f));
        }
    }
    wb.sheets.push(sums);
    let mut e = SheetEngine::new();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
        .unwrap();
    e.recalculate().unwrap();
    e
}

fn same(a: &CellValue, b: &CellValue) -> bool {
    match (a, b) {
        (CellValue::Number(a), CellValue::Number(b)) => (a - b).abs() < 1e-6,
        (a, b) => a == b,
    }
}

fn check(e: &SheetEngine, what: &str) {
    let wb = e.workbook().unwrap();
    for col in 0..2 {
        let line = |i: u32| Line {
            ws: &wb.sheets[0],
            index: 1 + i + 3 * col,
            column: col == 0,
        };
        for (r, (_, want)) in (0..).zip(wanted(&line(0), &line(1), &line(2))) {
            let cell = wb.sheets[1].cell(r, col).unwrap();
            let f = &cell.formula.as_ref().unwrap().text;
            assert!(
                same(&cell.value, &want),
                "{what}\n{f}: {:?}, not {want:?}",
                cell.value
            );
        }
    }
}

#[test]
fn whole_columns_and_rows_count_every_cell() {
    edits(150, &[4999, 8999]);
}

/// `cargo test --release -p bo-engine --test sheet_whole_columns -- --ignored`
#[test]
#[ignore = "a minute in a release build: cells down to the last row"]
fn whole_columns_and_rows_with_cells_at_the_end_of_the_grid() {
    edits(600, &[4999, 8999, 900_000, ROWS - 1]);
}

fn edits(times: u32, far_rows: &[u32]) {
    let mut e = book();
    check(&e, "an empty sheet");
    let mut rnd = Random(20_261_228);
    // The used cells grow in the middle of the edits, and shrink again.
    for i in 0..times {
        let far = i > times / 4;
        let (r, c) = if rnd.below(2) == 0 {
            let far = far && rnd.below(4) == 0;
            let r = if far { rnd.of(far_rows) } else { rnd.below(60) };
            (r, 1 + rnd.below(3))
        } else {
            let far = far && rnd.below(4) == 0;
            let c = if far {
                rnd.of(&[300, 8999, COLS - 1])
            } else {
                rnd.below(40)
            };
            (4 + rnd.below(3), c)
        };
        let v = rnd.of(&[
            "", "", "", "k1", "K1", "k2", "k3", "k3", "x", "7", "7", "-3.5", "12", "=1/0", "=NA()",
            "TRUE", "'7", "=\"k3\"",
        ]);
        let what = if rnd.below(8) == 0 {
            format!("{i}: undo {}", e.undo().unwrap())
        } else {
            e.set_input(0, r, c, v).unwrap();
            format!("{i}: {} = {v}", CellRef::new(r, c))
        };
        check(&e, &what);
    }
}
