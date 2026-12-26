//! Expected layouts and levels below are worked out by hand.

use super::*;
use crate::formula::BoFormula;
use crate::ops::{delete_rows, insert_rows};

fn rng(s: &str) -> CellRange {
    CellRange::parse(s).unwrap()
}

fn level(ws: &Worksheet, r: u32) -> u8 {
    ws.rows.get(&r).map_or(0, |i| i.outline_level)
}

fn levels(ws: &Worksheet, n: u32) -> Vec<u8> {
    (0..n).map(|r| level(ws, r)).collect()
}

fn put_formula(ws: &mut Worksheet, a1: &str, f: &str) {
    let r = CellRef::parse(a1).unwrap();
    let mut c = Cell::new(CellValue::Empty);
    c.formula = Some(Formula::normal(f).into());
    ws.set_cell(r.row, r.col, c);
}

fn formula(ws: &Worksheet, r: u32, c: u32) -> Option<String> {
    ws.cell(r, c)
        .and_then(|x| x.formula.as_ref())
        .map(|f| f.text.clone())
}

fn text(ws: &Worksheet, r: u32, c: u32) -> Option<String> {
    ws.cell(r, c).and_then(|x| x.value.as_text())
}

#[test]
fn groups_and_ungroups_rows_and_columns() {
    let mut ws = Worksheet::new("Sheet1");
    assert!(group(&mut ws, true, 1, 3, false));
    assert!(group(&mut ws, true, 2, 2, false));
    assert_eq!(levels(&ws, 5), vec![0, 1, 2, 1, 0]);
    assert_eq!(ws.format.outline_level_row, 2);
    assert!(group(&mut ws, true, 1, 3, true));
    assert_eq!(levels(&ws, 5), vec![0, 0, 1, 0, 0]);
    // Rows with nothing left are dropped from the row map.
    assert!(!ws.rows.contains_key(&1));
    assert!(!group(&mut ws, true, 5, 6, true));
    assert!(group(&mut ws, false, 1, 2, false));
    assert_eq!(ws.col_info(1).map(|c| c.outline_level), Some(1));
    assert_eq!(ws.col_info(2).map(|c| c.outline_level), Some(1));
    assert_eq!(ws.col_info(3), None);
    assert_eq!(ws.format.outline_level_col, 1);
    for _ in 0..10 {
        group(&mut ws, true, 0, 0, false);
    }
    assert_eq!(level(&ws, 0), MAX_LEVEL);
    clear_outline(&mut ws, None);
    assert_eq!(ws.format.outline_level_row, 0);
    assert_eq!(ws.format.outline_level_col, 0);
    assert_eq!(ws.cols.len(), 0);
}

#[test]
fn auto_outline_finds_nested_row_groups() {
    let mut ws = Worksheet::new("Sheet1");
    for r in [1, 2, 4, 5] {
        ws.set_cell(r, 1, Cell::new(CellValue::Number(1.0)));
    }
    put_formula(&mut ws, "B4", "SUM(B2:B3)");
    put_formula(&mut ws, "B7", "SUM(B5:B6)");
    put_formula(&mut ws, "B8", "SUBTOTAL(9,B2:B7)");
    // Not one block next to B9: no group.
    put_formula(&mut ws, "B9", "B4+B7");
    let o = auto_outline(&mut ws, rng("A1:C9"), true, true);
    assert_eq!(
        o,
        AutoOutline {
            row_levels: 2,
            col_levels: 0
        }
    );
    assert_eq!(levels(&ws, 9), vec![0, 2, 2, 1, 2, 2, 1, 0, 0]);
    assert_eq!(ws.format.outline_level_row, 2);
    assert_eq!(ws.props.summary_below, None);
}

#[test]
fn auto_outline_summary_above_and_columns() {
    let mut ws = Worksheet::new("Bảng 1");
    put_formula(&mut ws, "B1", "SUM(B2:B3)");
    // Sheet-qualified with its own name counts; another sheet does not.
    put_formula(&mut ws, "E2", "SUM('Bảng 1'!B2:D2)");
    put_formula(&mut ws, "E3", "SUM(Khác!B3:D3)");
    let o = auto_outline(&mut ws, rng("A1:E3"), true, true);
    assert_eq!(
        o,
        AutoOutline {
            row_levels: 1,
            col_levels: 1
        }
    );
    assert_eq!(levels(&ws, 4), vec![0, 1, 1, 0]);
    assert_eq!(ws.props.summary_below, Some(false));
    assert_eq!(ws.props.summary_right, None);
    let col_levels: Vec<u8> = (0..6)
        .map(|c| ws.col_info(c).map_or(0, |i| i.outline_level))
        .collect();
    assert_eq!(col_levels, vec![0, 1, 1, 1, 0, 0]);
    assert_eq!(ws.format.outline_level_col, 1);
    // Rows only: the column outline stays.
    let o = auto_outline(&mut ws, rng("A1:E3"), true, false);
    assert_eq!(o.col_levels, 0);
    assert_eq!(ws.format.outline_level_col, 1);
}

/// Region | Month | Revenue — North 10, 20; South 5, 7, 8; Centre 4.
fn sales() -> Workbook {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    let rows: [(&str, f64, f64); 6] = [
        ("Bắc", 1.0, 10.0),
        ("Bắc", 2.0, 20.0),
        ("Nam", 1.0, 5.0),
        ("nam", 2.0, 7.0),
        ("Nam", 3.0, 8.0),
        ("Trung", 1.0, 4.0),
    ];
    for (i, h) in ["Khu vực", "Tháng", "Doanh thu"].iter().enumerate() {
        ws.set_cell(0, i as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for (r, (a, b, c)) in rows.iter().enumerate() {
        let r = r as u32 + 1;
        ws.set_cell(r, 0, Cell::new(CellValue::Text((*a).into())));
        ws.set_cell(r, 1, Cell::new(CellValue::Number(*b)));
        ws.set_cell(r, 2, Cell::new(CellValue::Number(*c)));
    }
    wb
}

fn spec(below: bool) -> SubtotalSpec {
    SubtotalSpec {
        range: rng("A1:C7"),
        group_by: 0,
        function: ConsolidateFn::Sum,
        columns: vec![2],
        replace: true,
        page_breaks: true,
        summary_below: below,
        label: None,
        grand_label: None,
    }
}

#[test]
fn subtotal_below_inserts_rows_formulas_and_outline() {
    let mut wb = sales();
    let adj = BoFormula::default();
    let r = subtotal(&mut wb, 0, &spec(true), &adj, &Locale::VI_VN).unwrap();
    assert_eq!(r.groups, 3);
    assert_eq!(r.range, rng("A1:C11"));
    assert_eq!(r.levels, 2);
    let ws = &wb.sheets[0];
    // Header; Bắc ×2; total; Nam ×3 (case-insensitive run); total; Trung; total; grand total.
    let labels: Vec<Option<String>> = (0..11).map(|r| text(ws, r, 0)).collect();
    let s = |x: &str| Some(x.to_owned());
    assert_eq!(
        labels,
        vec![
            s("Khu vực"),
            s("Bắc"),
            s("Bắc"),
            s("Tổng: Bắc"),
            s("Nam"),
            s("nam"),
            s("Nam"),
            s("Tổng: Nam"),
            s("Trung"),
            s("Tổng: Trung"),
            s("Tổng cộng"),
        ]
    );
    assert_eq!(formula(ws, 3, 2), s("SUBTOTAL(9,C2:C3)"));
    assert_eq!(formula(ws, 7, 2), s("SUBTOTAL(9,C5:C7)"));
    assert_eq!(formula(ws, 9, 2), s("SUBTOTAL(9,C9:C9)"));
    assert_eq!(formula(ws, 10, 2), s("SUBTOTAL(9,C2:C10)"));
    assert_eq!(formula(ws, 3, 1), None);
    assert_eq!(levels(ws, 11), vec![0, 2, 2, 1, 2, 2, 2, 1, 2, 1, 0]);
    assert_eq!(ws.format.outline_level_row, 2);
    // Page breaks after the first two subtotal rows.
    assert_eq!(ws.page_setup.row_breaks, vec![3, 7]);
    assert_eq!(ws.props.summary_below, None);

    // Again with "replace": the same result, not nested subtotals.
    let mut again = spec(true);
    again.range = r.range;
    let r2 = subtotal(&mut wb, 0, &again, &adj, &Locale::VI_VN).unwrap();
    assert_eq!(r2.range, rng("A1:C11"));
    let ws = &wb.sheets[0];
    assert_eq!(formula(ws, 10, 2), s("SUBTOTAL(9,C2:C10)"));
    assert_eq!(levels(ws, 12), vec![0, 2, 2, 1, 2, 2, 2, 1, 2, 1, 0, 0]);
    assert_eq!(ws.page_setup.row_breaks, vec![3, 7]);
    assert!(ws.cell(11, 0).is_none());

    // Remove all: back to the list.
    let back = remove_subtotals(&mut wb, 0, r2.range, &adj).unwrap().0;
    assert_eq!(back, rng("A1:C7"));
    let ws = &wb.sheets[0];
    assert_eq!(wb.sheets[0].cells, sales().sheets[0].cells);
    assert_eq!(ws.format.outline_level_row, 0);
    assert_eq!(ws.page_setup.row_breaks, Vec::<u32>::new());
}

#[test]
fn subtotal_above_with_average_and_english_labels() {
    let mut wb = sales();
    let mut sp = spec(false);
    sp.function = ConsolidateFn::Average;
    sp.columns = vec![1, 2];
    sp.page_breaks = true;
    let r = subtotal(&mut wb, 0, &sp, &BoFormula::default(), &Locale::EN_US).unwrap();
    assert_eq!(r.range, rng("A1:C11"));
    let ws = &wb.sheets[0];
    let s = |x: &str| Some(x.to_owned());
    assert_eq!(text(ws, 1, 0), s("Total of all"));
    assert_eq!(formula(ws, 1, 2), s("SUBTOTAL(1,C3:C11)"));
    assert_eq!(text(ws, 2, 0), s("Total: Bắc"));
    assert_eq!(formula(ws, 2, 1), s("SUBTOTAL(1,B4:B5)"));
    assert_eq!(formula(ws, 2, 2), s("SUBTOTAL(1,C4:C5)"));
    assert_eq!(text(ws, 3, 0), s("Bắc"));
    assert_eq!(formula(ws, 5, 2), s("SUBTOTAL(1,C7:C9)"));
    assert_eq!(text(ws, 9, 0), s("Total: Trung"));
    assert_eq!(formula(ws, 9, 2), s("SUBTOTAL(1,C11:C11)"));
    assert_eq!(text(ws, 10, 0), s("Trung"));
    assert_eq!(levels(ws, 11), vec![0, 0, 1, 2, 2, 1, 2, 2, 2, 1, 2]);
    assert_eq!(ws.props.summary_below, Some(false));
    // Breaks before the second and third subtotal rows.
    assert_eq!(ws.page_setup.row_breaks, vec![4, 8]);
}

#[test]
fn subtotal_errors() {
    let mut wb = sales();
    let adj = BoFormula::default();
    let mut sp = spec(true);
    sp.group_by = 5;
    assert_eq!(
        subtotal(&mut wb, 0, &sp, &adj, &Locale::VI_VN),
        Err("badColumn".into())
    );
    let mut sp = spec(true);
    sp.range = rng("A1:C1");
    assert_eq!(
        subtotal(&mut wb, 0, &sp, &adj, &Locale::VI_VN),
        Err("noData".into())
    );
}

#[test]
fn show_level_hides_detail_and_marks_collapsed() {
    let mut wb = sales();
    subtotal(
        &mut wb,
        0,
        &spec(true),
        &BoFormula::default(),
        &Locale::VI_VN,
    )
    .unwrap();
    let ws = &mut wb.sheets[0];
    let hidden = |ws: &Worksheet| -> Vec<u32> {
        (0..11)
            .filter(|r| ws.rows.get(r).is_some_and(|i| i.hidden))
            .collect()
    };
    let collapsed = |ws: &Worksheet| -> Vec<u32> {
        (0..11)
            .filter(|r| ws.rows.get(r).is_some_and(|i| i.collapsed))
            .collect()
    };
    show_level(ws, true, 2, true);
    assert_eq!(hidden(ws), vec![1, 2, 4, 5, 6, 8]);
    assert_eq!(collapsed(ws), vec![3, 7, 9]);
    show_level(ws, true, 1, true);
    assert_eq!(hidden(ws), vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
    // The hidden subtotal rows stay marked: expanding the grand total later shows them
    // with their own groups still collapsed.
    assert_eq!(collapsed(ws), vec![3, 7, 9, 10]);
    show_level(ws, true, 3, true);
    assert_eq!(hidden(ws), Vec::<u32>::new());
    assert_eq!(collapsed(ws), Vec::<u32>::new());
}

#[test]
fn outline_groups_and_show_hide_detail() {
    let mut wb = sales();
    subtotal(
        &mut wb,
        0,
        &spec(true),
        &BoFormula::default(),
        &Locale::VI_VN,
    )
    .unwrap();
    let ws = &mut wb.sheets[0];
    let hidden = |ws: &Worksheet| -> Vec<u32> {
        (0..11)
            .filter(|r| ws.rows.get(r).is_some_and(|i| i.hidden))
            .collect()
    };
    // Levels after the subtotal: rows 1-2, 4-6, 8 detail (2), 3, 7, 9 subtotals (1),
    // 10 grand total (0) — one level-1 group 1..=9 summarised by row 10 and three
    // level-2 groups summarised by rows 3, 7, 9.
    let g = |level, first, last, summary, collapsed| OutlineGroup {
        level,
        first,
        last,
        summary: Some(summary),
        collapsed,
    };
    assert_eq!(
        outline_groups(ws, true, true, 100),
        vec![
            g(1, 1, 9, 10, false),
            g(2, 1, 2, 3, false),
            g(2, 4, 6, 7, false),
            g(2, 8, 8, 9, false),
        ]
    );
    assert_eq!(outline_groups(ws, true, true, 2).len(), 2);
    // − on the subtotal row 7 hides rows 4-6 only.
    assert!(set_detail(ws, true, 7, false, true));
    assert_eq!(hidden(ws), vec![4, 5, 6]);
    assert!(ws.rows.get(&7).is_some_and(|i| i.collapsed));
    assert!(outline_groups(ws, true, true, 100)[2].collapsed);
    // Hide Detail with a detail row selected: the innermost expanded group (8).
    assert!(set_detail(ws, true, 8, false, true));
    assert_eq!(hidden(ws), vec![4, 5, 6, 8]);
    // − on the grand total hides everything; + shows the subtotals again with the
    // groups of rows 7 and 9 still collapsed, group 1-2 open as before.
    assert!(set_detail(ws, true, 10, false, true));
    assert_eq!(hidden(ws), (1..10).collect::<Vec<_>>());
    assert!(set_detail(ws, true, 10, true, true));
    assert_eq!(hidden(ws), vec![4, 5, 6, 8]);
    assert!(!ws.rows.get(&10).is_some_and(|i| i.collapsed));
    // + on row 7 shows its detail; showing it again changes nothing.
    assert!(set_detail(ws, true, 7, true, true));
    assert_eq!(hidden(ws), vec![8]);
    assert!(!set_detail(ws, true, 7, true, true));
    // Level 1, then + on the grand total: subtotals shown, each group collapsed.
    show_level(ws, true, 1, true);
    assert!(set_detail(ws, true, 10, true, true));
    assert_eq!(hidden(ws), vec![1, 2, 4, 5, 6, 8]);
}

#[test]
fn column_groups_summary_left() {
    let mut ws = Worksheet::new("Sheet1");
    group(&mut ws, false, 2, 4, false);
    // Summary columns on the left (summaryRight = 0): column 1 summarises 2..=4.
    assert_eq!(
        outline_groups(&ws, false, false, 10),
        vec![OutlineGroup {
            level: 1,
            first: 2,
            last: 4,
            summary: Some(1),
            collapsed: false
        }]
    );
    assert!(set_detail(&mut ws, false, 1, false, false));
    assert!((2..=4).all(|c| ws.col_info(c).is_some_and(|i| i.hidden)));
    assert!(ws.col_info(1).is_some_and(|i| i.collapsed));
    assert!(set_detail(&mut ws, false, 1, true, false));
    assert!((1..=4).all(|c| !ws.col_info(c).is_some_and(|i| i.hidden || i.collapsed)));
    // A group starting at the first column has no summary before it.
    let mut ws = Worksheet::new("Sheet1");
    group(&mut ws, false, 0, 1, false);
    assert_eq!(outline_groups(&ws, false, false, 10)[0].summary, None);
}

/// Subtotal with every row inserted / deleted on its own, from the last to the first: the
/// plain procedure the one-pass version must equal.
#[allow(clippy::too_many_lines)]
fn one_by_one(
    wb: &mut Workbook,
    sheet: usize,
    spec: &SubtotalSpec,
    adj: &dyn FormulaAdjuster,
    locale: &Locale,
) -> Result<SubtotalResult, String> {
    let mut range = spec.range;
    let (c0, c1) = (range.first.col, range.last.col);
    if !(c0..=c1).contains(&spec.group_by)
        || spec.columns.is_empty()
        || spec.columns.iter().any(|c| !(c0..=c1).contains(c))
    {
        return Err("badColumn".into());
    }
    if spec.replace {
        let rows: Vec<u32> = (range.first.row..=range.last.row)
            .filter(|&r| is_subtotal_row(&wb.sheets[sheet], r, c0, c1))
            .collect();
        for &r in rows.iter().rev() {
            delete_rows(wb, sheet, r, 1, adj).map_err(|e| format!("{e:?}"))?;
        }
        (range, _) = remove_subtotals(
            wb,
            sheet,
            CellRange::new(
                range.first,
                CellRef::new(range.last.row - rows.len() as u32, c1),
            ),
            adj,
        )?;
    }
    let header = range.first.row;
    if range.last.row <= header {
        return Err("noData".into());
    }
    let vi = *locale == Locale::VI_VN;
    let label = spec
        .label
        .clone()
        .unwrap_or_else(|| (if vi { "Tổng: {0}" } else { "Total: {0}" }).to_owned());
    let grand = spec
        .grand_label
        .clone()
        .unwrap_or_else(|| (if vi { "Tổng cộng" } else { "Total of all" }).to_owned());
    // Runs of equal values (displayed text, case-insensitive); existing subtotal rows
    // end a run and get no subtotal of their own.
    let mut groups: Vec<(u32, u32, String)> = Vec::new();
    {
        let wbr: &Workbook = wb;
        let ws = &wbr.sheets[sheet];
        let mut cur: Option<(u32, u32, String, String)> = None;
        for r in header + 1..=range.last.row {
            if is_subtotal_row(ws, r, c0, c1) {
                if let Some((a, b, _, t)) = cur.take() {
                    groups.push((a, b, t));
                }
                continue;
            }
            let text = ws
                .cell(r, spec.group_by)
                .map(|c| format_cell(wbr, c, locale).text)
                .unwrap_or_default();
            let key = text.trim().to_lowercase();
            match &mut cur {
                Some((_, b, k, _)) if *k == key => *b = r,
                _ => {
                    if let Some((a, b, _, t)) = cur.take() {
                        groups.push((a, b, t));
                    }
                    cur = Some((r, r, key, text));
                }
            }
        }
        if let Some((a, b, _, t)) = cur {
            groups.push((a, b, t));
        }
    }
    if groups.is_empty() {
        return Err("noData".into());
    }
    let n = spec.function.subtotal_number();
    let formula = |col: u32, a: u32, b: u32| {
        let l = col_to_letters(col);
        Formula::normal(&format!("SUBTOTAL({n},{l}{}:{l}{})", a + 1, b + 1))
    };
    // Writes a summary row at `at` over rows `a..=b`, styles taken from row `like`.
    let write = |wb: &mut Workbook, at: u32, a: u32, b: u32, like: u32, caption: &str| {
        let ws = &mut wb.sheets[sheet];
        let style_of = |ws: &Worksheet, c: u32| ws.cell(like, c).map_or(0, |x| x.style);
        let s = style_of(ws, spec.group_by);
        let mut cell = Cell::new(CellValue::Text(caption.to_owned()));
        cell.style = s;
        ws.set_cell(at, spec.group_by, cell);
        for &c in &spec.columns {
            if c == spec.group_by {
                continue;
            }
            let mut cell = Cell::new(CellValue::Empty);
            cell.formula = Some(formula(c, a, b).into());
            cell.style = style_of(ws, c);
            ws.set_cell(at, c, cell);
        }
    };
    let insert = |wb: &mut Workbook, at: u32| {
        insert_rows(wb, sheet, at, 1, adj).map_err(|e| format!("{e:?}"))
    };
    let count = groups.len() as u32;
    let mut summary_rows = Vec::with_capacity(groups.len());
    if spec.summary_below {
        for (i, (a, b, text)) in groups.iter().enumerate().rev() {
            insert(wb, b + 1)?;
            write(wb, b + 1, *a, *b, *b, &label.replace("{0}", text));
            // Rows of the groups below moved down by the rows inserted before them.
            summary_rows.push(b + 1 + i as u32);
        }
        let end = range.last.row + count;
        insert(wb, end + 1)?;
        write(wb, end + 1, header + 1, end, end, &grand);
        range.last.row = end + 1;
    } else {
        for (i, (a, b, text)) in groups.iter().enumerate().rev() {
            insert(wb, *a)?;
            write(wb, *a, a + 1, b + 1, a + 1, &label.replace("{0}", text));
            // +1 for the grand total row inserted above everything below.
            summary_rows.push(a + i as u32 + 1);
        }
        let end = range.last.row + count;
        insert(wb, header + 1)?;
        write(wb, header + 1, header + 2, end + 1, header + 2, &grand);
        range.last.row = end + 1;
    }
    let ws = &mut wb.sheets[sheet];
    if spec.page_breaks {
        // `rowBreaks/brk/@id` (§18.3.1.74, §18.3.1.6) is the row after which the page breaks.
        summary_rows.sort_unstable();
        let breaks: Vec<u32> = if spec.summary_below {
            summary_rows[..summary_rows.len() - 1].to_vec()
        } else {
            summary_rows[1..].iter().map(|r| r - 1).collect()
        };
        for b in breaks {
            if !ws.page_setup.row_breaks.contains(&b) {
                ws.page_setup.row_breaks.push(b);
            }
        }
        ws.page_setup.row_breaks.sort_unstable();
    }
    let rows_range = CellRange::new(
        CellRef::new(range.first.row, c0),
        CellRef::new(range.last.row, c1),
    );
    let o = auto_outline(ws, rows_range, true, false);
    // §18.3.1.61: summary rows above their detail.
    ws.props.summary_below = if spec.summary_below {
        None
    } else {
        Some(false)
    };
    Ok(SubtotalResult {
        groups: count,
        range,
        levels: o.row_levels,
        change: RowsChange::default(),
    })
}

/// Lists with formulas inside and outside, merges, notes, row settings, subtotals already
/// there: one pass gives the workbook of the plain procedure.
#[test]
fn subtotal_in_one_pass_equals_row_by_row() {
    let adj = crate::formula::BoFormula::new();
    let locale = Locale::EN_US;
    for seed in 1..=60u32 {
        let mut x = seed.wrapping_mul(2_654_435_761);
        let mut next = |n: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) % n
        };
        let mut wb = Workbook::new();
        wb.sheets.push(Worksheet::new("Other"));
        let n = 4 + next(30);
        let top = next(3);
        let ws = &mut wb.sheets[0];
        for c in 0..4 {
            ws.set_cell(top, c, Cell::new(CellValue::Text(format!("H{c}"))));
        }
        for r in top + 1..=top + n {
            let g = ["a", "A", "b", "c"][next(4) as usize];
            let mut cell = Cell::new(CellValue::Text(g.into()));
            cell.style = 0;
            ws.set_cell(r, 0, cell);
            ws.set_cell(r, 1, Cell::new(CellValue::Number(f64::from(next(50)))));
            ws.set_cell(r, 2, Cell::new(CellValue::Number(f64::from(next(9)))));
            put_formula(ws, &format!("D{}", r + 1), &format!("B{0}*C{0}+B$1", r + 1));
            if next(4) == 0 {
                ws.rows.insert(
                    r,
                    RowInfo {
                        height: Some(f64::from(20 + next(5))),
                        ..RowInfo::default()
                    },
                );
            }
        }
        put_formula(
            ws,
            "H2",
            &format!("SUM(B1:B{})+B{}", top + n + 1, top + n / 2 + 1),
        );
        put_formula(ws, "H40", "SUM(D:D)+COUNT(A5:A1048576)");
        let row = top + 1 + next(n - 1);
        ws.merges.push(CellRange::new(
            CellRef::new(row, 5),
            CellRef::new(row + 1, 6),
        ));
        ws.data_validations.push(bo_model::sheet::DataValidation {
            sqref: vec![rng(&format!("B{}:B{}", top + 2, top + n))],
            formula1: Some(format!("$B${}", top + 3)),
            ..Default::default()
        });
        ws.page_setup.row_breaks = vec![top + 2, top + n + 3];
        put_formula(
            &mut wb.sheets[1],
            "A1",
            &format!("SUM(Sheet1!B{}:B{})", top + 2, top + n),
        );
        let mut s = SubtotalSpec {
            range: CellRange::new(CellRef::new(top, 0), CellRef::new(top + n, 3)),
            group_by: 0,
            function: ConsolidateFn::Sum,
            columns: vec![1, 3],
            replace: false,
            page_breaks: next(2) == 0,
            summary_below: next(2) == 0,
            label: None,
            grand_label: None,
        };
        let mut plain = wb.clone();
        // Then again on the result: added to it, or replacing it.
        for round in 0..3 {
            let before = wb.sheets[0].cells.clone();
            let a = subtotal(&mut wb, 0, &s, &adj, &locale).unwrap();
            let b = one_by_one(&mut plain, 0, &s, &adj, &locale).unwrap();
            assert_eq!(
                (a.groups, a.range, a.levels),
                (b.groups, b.range, b.levels),
                "seed {seed} round {round}"
            );
            // The change reported goes back to the same cells (formula texts aside).
            let mut back = wb.sheets[0].cells.clone();
            let (mut undo, cells) = a.change.clone().inverse();
            undo.move_cells(&mut back);
            back.extend(cells);
            assert_eq!(undo.removed.len(), (a.change.inserted.len()) * 3);
            assert!(back.keys().eq(before.keys()), "seed {seed} round {round}");
            assert!(back
                .values()
                .zip(before.values())
                .all(|(p, q)| p.value == q.value && p.style == q.style));
            for (p, q) in wb.sheets.iter().zip(&plain.sheets) {
                assert_eq!(p.cells, q.cells, "seed {seed} round {round}");
                assert_eq!(p.rows, q.rows, "seed {seed} round {round}");
                assert_eq!(p.merges, q.merges);
                assert_eq!(p.data_validations, q.data_validations);
                assert_eq!(p.page_setup.row_breaks, q.page_setup.row_breaks);
                assert_eq!(p.props.summary_below, q.props.summary_below);
                assert_eq!(p.format.outline_level_row, q.format.outline_level_row);
            }
            s.range = a.range;
            s.replace = round == 0;
            s.summary_below = next(2) == 0;
        }
    }
}

/// A list that leaves no room for its totals is refused, untouched.
#[test]
fn subtotal_needs_room_below() {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    for r in MAX_ROWS - 4..MAX_ROWS {
        ws.set_cell(r, 0, Cell::new(CellValue::Text("x".into())));
        ws.set_cell(r, 1, Cell::new(CellValue::Number(1.0)));
    }
    let s = SubtotalSpec {
        range: CellRange::new(CellRef::new(MAX_ROWS - 4, 0), CellRef::new(MAX_ROWS - 1, 1)),
        ..spec(true)
    };
    let s = SubtotalSpec {
        group_by: 0,
        columns: vec![1],
        ..s
    };
    let before = wb.sheets[0].cells.clone();
    let r = subtotal(
        &mut wb,
        0,
        &s,
        &crate::formula::BoFormula::new(),
        &Locale::EN_US,
    );
    assert_eq!(r.unwrap_err(), "tooManyRows");
    assert_eq!(wb.sheets[0].cells, before);
}
