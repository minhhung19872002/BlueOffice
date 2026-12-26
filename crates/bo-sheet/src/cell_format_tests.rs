use super::*;
use crate::style::{apply_borders, apply_patch, BorderPreset, BorderSpec, StylePatch};
use bo_model::sheet::{CellRef, CellValue, MAX_COLS, MAX_ROWS};

fn rng(s: &str) -> CellRange {
    CellRange::parse(s).unwrap()
}

fn state(wb: &Workbook, s: &str) -> RangeFormat {
    range_format(wb, 0, &[rng(s)], &Locale::EN_US)
}

fn bold() -> StylePatch {
    StylePatch {
        bold: Some(true),
        ..StylePatch::default()
    }
}

fn line(edge: EdgeName, style: &str, color: &str) -> EdgeSpec {
    EdgeSpec {
        edge,
        style: style.into(),
        color: color.into(),
    }
}

fn shown(style: &str, color: &str) -> EdgeState {
    EdgeState {
        style: style.into(),
        color: color.into(),
    }
}

#[test]
fn what_cells_do_not_share_is_empty() {
    let mut wb = Workbook::new();
    assert!(apply_patch(&mut wb, 0, rng("A1"), &bold()));
    let s = state(&wb, "A1:B2");
    assert_eq!((s.bold, s.italic), (None, Some(false)));
    assert_eq!(s.font_size, Some(11.0));
    assert_eq!(state(&wb, "A1").bold, Some(true));
    assert_eq!(s.merged, Some(false));
    assert!(s.has_rows && s.has_cols);
    wb.sheets[0].merges.push(rng("A1:B1"));
    assert_eq!(state(&wb, "A1:B2").merged, None);
    let one = state(&wb, "A1:B1");
    assert_eq!(one.merged, Some(true));
    assert!(!one.has_cols, "a merged cell has no line inside");
}

#[test]
fn a_line_belongs_to_both_cells() {
    let mut wb = Workbook::new();
    let spec = BorderSpec {
        preset: BorderPreset::Right,
        style: "thick".into(),
        color: Some("FF0000".into()),
    };
    assert!(apply_borders(&mut wb, 0, rng("A1"), &spec));
    assert_eq!(state(&wb, "B1").edges.left, Some(shown("thick", "FF0000")));
    assert_eq!(
        state(&wb, "A1:B1").edges.inner_vertical,
        Some(shown("thick", "FF0000"))
    );
    // Taking it away from B1 takes it from A1.
    let none = [line(EdgeName::Left, "", "")];
    assert!(set_edges(&mut wb, 0, rng("B1"), &none));
    assert_eq!(state(&wb, "A1").edges.right, Some(shown("", "")));
}

#[test]
fn single_sides_and_diagonals() {
    let mut wb = Workbook::new();
    let specs = [
        line(EdgeName::Top, "double", ""),
        line(EdgeName::InnerHorizontal, "hair", "00FF00"),
        line(EdgeName::DiagonalUp, "thin", "0000FF"),
    ];
    assert!(set_edges(&mut wb, 0, rng("B2:C4"), &specs));
    let e = state(&wb, "B2:C4").edges;
    assert_eq!(e.top, Some(shown("double", "")));
    assert_eq!(e.inner_horizontal, Some(shown("hair", "00FF00")));
    assert_eq!(e.diagonal_up, Some(shown("thin", "0000FF")));
    assert_eq!(e.diagonal_down, Some(shown("", "")));
    assert_eq!(e.inner_vertical, Some(shown("", "")));
    // One half of the selection has the upper line at its top, the other a line inside.
    assert_eq!(state(&wb, "B1:C4").edges.inner_horizontal, None);
    let off = [line(EdgeName::DiagonalUp, "none", "")];
    assert!(set_edges(&mut wb, 0, rng("B2:C4"), &off));
    let xf = wb
        .styles
        .xf(wb.sheets[0].cell(1, 1).unwrap().style)
        .unwrap();
    let b = &wb.styles.borders[xf.border_id as usize];
    assert_eq!(b.diagonal, BorderEdge::default());
}

#[test]
fn whole_columns_and_rows_use_their_records() {
    let mut wb = Workbook::new();
    wb.sheets[0].set_a1("B2", CellValue::Number(1.0));
    let col = CellRange::new(CellRef::new(0, 1), CellRef::new(MAX_ROWS - 1, 2));
    assert!(apply_patch(&mut wb, 0, col, &bold()));
    assert_eq!(wb.sheets[0].cells.len(), 1);
    assert_eq!(state(&wb, "B1:C900").bold, Some(true));
    assert_eq!(state(&wb, "A1:C9").bold, None);
    let row = CellRange::new(CellRef::new(4, 0), CellRef::new(4, MAX_COLS - 1));
    let italic = StylePatch {
        italic: Some(true),
        ..StylePatch::default()
    };
    assert!(apply_patch(&mut wb, 0, row, &italic));
    let crossing = state(&wb, "B5:C5");
    assert_eq!((crossing.bold, crossing.italic), (Some(true), Some(true)));
    assert_eq!(state(&wb, "D5:Z5").bold, Some(false));
    assert_eq!(state(&wb, "D5:Z5").italic, Some(true));
    // A new cell in a formatted column keeps the format when only one property changes.
    let red = StylePatch {
        font_color: Some("FF0000".into()),
        ..StylePatch::default()
    };
    assert!(apply_patch(&mut wb, 0, rng("C20"), &red));
    assert_eq!(state(&wb, "C20").bold, Some(true));
    // The upper line of the columns is the upper line of their first cells.
    assert!(set_edges(
        &mut wb,
        0,
        col,
        &[line(EdgeName::Top, "thin", "")]
    ));
    assert_eq!(state(&wb, "B1:C1").edges.top, Some(shown("thin", "")));
    assert_eq!(state(&wb, "B3:C9").edges.top, Some(shown("", "")));
    let all = CellRange::new(CellRef::new(0, 0), CellRef::new(MAX_ROWS - 1, MAX_COLS - 1));
    assert!(apply_patch(&mut wb, 0, all, &bold()));
    assert_eq!(state(&wb, "A1:Z99").bold, Some(true));
}

#[test]
fn patterns_and_gradients() {
    let mut wb = Workbook::new();
    let fill = |pattern: &str, color: Option<&str>, pc: Option<&str>| StylePatch {
        fill_pattern: Some(pattern.into()),
        fill_color: color.map(Into::into),
        pattern_color: pc.map(Into::into),
        ..StylePatch::default()
    };
    apply_patch(
        &mut wb,
        0,
        rng("A1"),
        &fill("lightUp", Some("FFFF00"), Some("FF0000")),
    );
    apply_patch(&mut wb, 0, rng("A2"), &fill("solid", Some("00FF00"), None));
    assert_eq!(state(&wb, "A1:A2").fill, None);
    // Only the background changes: the pattern of A1 stays.
    apply_patch(
        &mut wb,
        0,
        rng("A1:A2"),
        &fill("keep", Some("0000FF"), None),
    );
    let a1 = state(&wb, "A1").fill.unwrap();
    assert_eq!(
        (
            a1.pattern.as_str(),
            a1.color.as_str(),
            a1.pattern_color.as_str()
        ),
        ("lightUp", "0000FF", "FF0000")
    );
    let a2 = state(&wb, "A2").fill.unwrap();
    assert_eq!(
        (a2.pattern.as_str(), a2.color.as_str()),
        ("solid", "0000FF")
    );
    let g = GradientSpec {
        path: true,
        degree: 0.0,
        inner: [0.5, 0.5, 0.5, 0.5],
        stops: vec![(0.0, "FFFFFF".into()), (1.0, "123456".into())],
    };
    let patch = StylePatch {
        gradient: Some(g.clone()),
        ..StylePatch::default()
    };
    apply_patch(&mut wb, 0, rng("A1"), &patch);
    assert_eq!(state(&wb, "A1").fill.unwrap().gradient, Some(g));
}
