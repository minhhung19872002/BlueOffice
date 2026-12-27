//! The formatting of a selection as the Format Cells dialog shows it, and the border edges it
//! sets (ECMA-376 Part 1, §18.8 Styles). A property the selected cells do not share is
//! `None`: the dialog shows it empty and leaves it alone unless the user sets it.

use std::collections::{HashMap, HashSet};

use bo_model::sheet::{
    Border, BorderEdge, CellAlignment, CellRange, CellXf, Fill, SheetColor, ThemeColors, Workbook,
    Worksheet,
};
use serde::{Deserialize, Serialize};

use crate::color::resolve_color;
use crate::numfmt::{format_code, Locale};
use crate::style::{color_of, GradientSpec};
use crate::style_area::{col_style, restyle_area, row_style};

/// The lines a selection can have (§18.8.4 `border`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeName {
    /// Upper side of the range.
    Top,
    /// Between its rows.
    InnerHorizontal,
    /// Lower side.
    Bottom,
    /// Left side.
    Left,
    /// Between its columns.
    InnerVertical,
    /// Right side.
    Right,
    /// Bottom-left to top-right in every cell.
    DiagonalUp,
    /// Top-left to bottom-right in every cell.
    DiagonalDown,
}

/// One line to set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeSpec {
    /// Which line.
    pub edge: EdgeName,
    /// Line style (§18.18.3 `ST_BorderStyle`); empty or `none` takes the line away.
    pub style: String,
    /// `RRGGBB`; empty = automatic.
    #[serde(default)]
    pub color: String,
}

/// A line as shown: style (empty = none) and colour (`RRGGBB`, empty = automatic).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize)]
pub struct EdgeState {
    /// Line style.
    pub style: String,
    /// Colour.
    pub color: String,
}

/// The lines of a selection; `None`: not the same everywhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgesState {
    /// Upper side.
    pub top: Option<EdgeState>,
    /// Between rows.
    pub inner_horizontal: Option<EdgeState>,
    /// Lower side.
    pub bottom: Option<EdgeState>,
    /// Left side.
    pub left: Option<EdgeState>,
    /// Between columns.
    pub inner_vertical: Option<EdgeState>,
    /// Right side.
    pub right: Option<EdgeState>,
    /// Rising diagonal.
    pub diagonal_up: Option<EdgeState>,
    /// Falling diagonal.
    pub diagonal_down: Option<EdgeState>,
}

/// A fill as shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FillState {
    /// `none`, `solid` or a pattern (§18.18.55).
    pub pattern: String,
    /// Background colour (the colour of a solid fill).
    pub color: String,
    /// Colour of the pattern (empty = automatic).
    pub pattern_color: String,
    /// The gradient, when the fill is one.
    pub gradient: Option<GradientSpec>,
}

/// The formatting a selection shares (`None`: its cells differ).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeFormat {
    /// Number format code.
    pub num_fmt: Option<String>,
    /// Font name.
    pub font_name: Option<String>,
    /// Font size in points.
    pub font_size: Option<f64>,
    /// Bold.
    pub bold: Option<bool>,
    /// Italic.
    pub italic: Option<bool>,
    /// Underline kind (`none`, `single`, …).
    pub underline: Option<String>,
    /// Strikethrough.
    pub strike: Option<bool>,
    /// `baseline`, `superscript`, `subscript`.
    pub vert_align: Option<String>,
    /// Font colour (empty = automatic).
    pub font_color: Option<String>,
    /// Fill.
    pub fill: Option<FillState>,
    /// Horizontal alignment (empty = general).
    pub h_align: Option<String>,
    /// Vertical alignment (empty = bottom).
    pub v_align: Option<String>,
    /// Wrap text.
    pub wrap: Option<bool>,
    /// Indent.
    pub indent: Option<u32>,
    /// `textRotation`.
    pub rotation: Option<u32>,
    /// Shrink to fit.
    pub shrink: Option<bool>,
    /// Reading order.
    pub reading_order: Option<u32>,
    /// Justify the last line too.
    pub justify_last_line: Option<bool>,
    /// Locked.
    pub locked: Option<bool>,
    /// Formula hidden.
    pub formula_hidden: Option<bool>,
    /// Merged: every cell, none, or some.
    pub merged: Option<bool>,
    /// The selection has lines between rows / between columns.
    pub has_rows: bool,
    /// See [`RangeFormat::has_rows`].
    pub has_cols: bool,
    /// The lines.
    pub edges: EdgesState,
    /// Font of the workbook's Normal style: name, size and colour (`RRGGBB`, empty: none).
    pub normal_font: (String, f64, String),
    /// The workbook's own number formats.
    pub custom_formats: Vec<String>,
}

fn hex_of(c: Option<&SheetColor>, theme: Option<&ThemeColors>) -> String {
    c.and_then(|c| resolve_color(c, theme))
        .map(|c| crate::color::hex((c.0, c.1, c.2)))
        .unwrap_or_default()
}

fn edge_state(e: &BorderEdge, theme: Option<&ThemeColors>) -> EdgeState {
    match e.style.as_deref() {
        None | Some("" | "none") => EdgeState::default(),
        Some(s) => EdgeState {
            style: s.to_owned(),
            color: hex_of(e.color.as_ref(), theme),
        },
    }
}

fn fill_state(fill: Option<&Fill>, theme: Option<&ThemeColors>) -> FillState {
    match fill {
        Some(Fill::Pattern(p)) => match p.pattern.as_deref() {
            None | Some("none") => FillState {
                pattern: "none".into(),
                ..FillState::default()
            },
            Some("solid") => FillState {
                pattern: "solid".into(),
                color: hex_of(p.fg.as_ref(), theme),
                ..FillState::default()
            },
            Some(kind) => FillState {
                pattern: kind.to_owned(),
                color: hex_of(p.bg.as_ref(), theme),
                pattern_color: hex_of(p.fg.as_ref(), theme),
                gradient: None,
            },
        },
        Some(Fill::Gradient(g)) => FillState {
            pattern: "none".into(),
            gradient: Some(GradientSpec {
                path: g.kind.as_deref() == Some("path"),
                degree: g.degree.unwrap_or(0.0),
                inner: [g.left, g.right, g.top, g.bottom].map(|v| v.unwrap_or(0.0)),
                stops: g
                    .stops
                    .iter()
                    .map(|(at, c)| (*at, hex_of(Some(c), theme)))
                    .collect(),
            }),
            ..FillState::default()
        },
        None => FillState {
            pattern: "none".into(),
            ..FillState::default()
        },
    }
}

/// The value all items share.
fn same<T: PartialEq>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.all(|x| x == first).then_some(first)
}

/// `range` without the rows and columns after the last used one, but one of them: those that
/// follow look the same.
fn used_part(ws: &Worksheet, range: &CellRange) -> CellRange {
    let row = ws
        .cells
        .keys()
        .next_back()
        .map_or(0, |k| k.0)
        .max(ws.rows.keys().next_back().copied().unwrap_or(0));
    let col = ws.cells.keys().map(|k| k.1).max().unwrap_or(0).max(
        ws.cols
            .iter()
            .map(|c| c.max.saturating_add(1))
            .max()
            .unwrap_or(0),
    );
    let merged = ws
        .merges
        .iter()
        .fold((0, 0), |(r, c), m| (r.max(m.last.row), c.max(m.last.col)));
    let mut out = *range;
    out.last.row = out.last.row.min(row.max(merged.0).max(range.first.row) + 2);
    out.last.col = out.last.col.min(col.max(merged.1).max(range.first.col) + 2);
    out
}

/// The styles met in a selection: of cells, and of the two cells at each kind of line.
#[derive(Default)]
struct Seen {
    cells: HashSet<u32>,
    top: HashSet<(u32, u32)>,
    bottom: HashSet<(u32, u32)>,
    left: HashSet<(u32, u32)>,
    right: HashSet<(u32, u32)>,
    rows: HashSet<(u32, u32)>,
    cols: HashSet<(u32, u32)>,
    merged: (bool, bool),
}

/// Styles of the cells `c0 - 1 ..= c1 + 1` of a row (one more on each side; the missing cell
/// before column A has the style `u32::MAX`, which has no border).
fn row_styles(ws: &Worksheet, r: u32, c0: u32, c1: u32, cols: &[u32]) -> Vec<u32> {
    let mut out = match row_style(ws, r) {
        Some(s) => vec![s; cols.len()],
        None => cols.to_vec(),
    };
    let from = c0.saturating_sub(1);
    for (&(_, c), cell) in ws.cells.range((r, from)..=(r, c1 + 1)) {
        if let Some(x) = out.get_mut((c + 1 - c0) as usize) {
            *x = cell.style;
        }
    }
    if c0 == 0 {
        out[0] = u32::MAX;
    }
    out
}

fn look(ws: &Worksheet, range: &CellRange, seen: &mut Seen) {
    let part = used_part(ws, range);
    let (r0, c0, r1, c1) = (part.first.row, part.first.col, part.last.row, part.last.col);
    let cols: Vec<u32> = (0..=(c1 + 2 - c0))
        .map(|i| (c0 + i).checked_sub(1).map_or(0, |c| col_style(ws, c)))
        .collect();
    let merges: Vec<CellRange> = ws
        .merges
        .iter()
        .filter(|m| m.first.row <= r1 && m.last.row >= r0 && m.first.col <= c1 && m.last.col >= c0)
        .copied()
        .collect();
    let within = |r: u32, c: u32| {
        merges.iter().position(|m| {
            m.first.row <= r && r <= m.last.row && m.first.col <= c && c <= m.last.col
        })
    };
    let blank = vec![u32::MAX; cols.len()];
    let mut above = match r0.checked_sub(1) {
        Some(r) => row_styles(ws, r, c0, c1, &cols),
        None => blank,
    };
    for r in r0..=r1 {
        let row = row_styles(ws, r, c0, c1, &cols);
        for c in c0..=c1 {
            let i = (c - c0 + 1) as usize;
            let m = within(r, c);
            seen.cells.insert(row[i]);
            if m.is_some() {
                seen.merged.0 = true;
            } else {
                seen.merged.1 = true;
            }
            if r == r0 {
                seen.top.insert((above[i], row[i]));
            } else if m.is_none() || within(r - 1, c) != m {
                seen.rows.insert((above[i], row[i]));
            }
            if c == c0 {
                seen.left.insert((row[i - 1], row[i]));
            } else if m.is_none() || within(r, c - 1) != m {
                seen.cols.insert((row[i - 1], row[i]));
            }
            if c == c1 {
                seen.right.insert((row[i], row[i + 1]));
            }
        }
        above = row;
    }
    let below = row_styles(ws, r1 + 1, c0, c1, &cols);
    for i in 1..=(c1 - c0 + 1) as usize {
        seen.bottom.insert((above[i], below[i]));
    }
}

/// The formatting shared by the cells of `ranges`.
pub fn range_format(
    wb: &Workbook,
    sheet: usize,
    ranges: &[CellRange],
    locale: &Locale,
) -> RangeFormat {
    let Some(ws) = wb.sheets.get(sheet) else {
        return RangeFormat::default();
    };
    let mut seen = Seen::default();
    for r in ranges {
        look(ws, r, &mut seen);
    }
    let theme = wb.theme.as_ref();
    let styles = &wb.styles;
    let xfs: Vec<CellXf> = seen
        .cells
        .iter()
        .map(|&s| styles.xf(s).cloned().unwrap_or_default())
        .collect();
    let fonts: Vec<_> = xfs
        .iter()
        .map(|x| {
            styles
                .fonts
                .get(x.font_id as usize)
                .or_else(|| styles.fonts.first())
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let aligns: Vec<CellAlignment> = xfs
        .iter()
        .map(|x| x.alignment.clone().unwrap_or_default())
        .collect();
    let prot = |f: fn(&bo_model::sheet::CellProtection) -> Option<bool>, default: bool| {
        same(
            xfs.iter()
                .map(|x| x.protection.as_ref().and_then(f).unwrap_or(default)),
        )
    };
    let border = |s: u32| {
        styles
            .xf(s)
            .and_then(|x| styles.borders.get(x.border_id as usize))
    };
    // A line belongs to either cell beside it; the first cell's own line wins.
    let line = |pairs: &HashSet<(u32, u32)>,
                near: fn(&Border) -> &BorderEdge,
                far: fn(&Border) -> &BorderEdge| {
        same(pairs.iter().map(|&(a, b)| {
            let one = border(a)
                .map(|x| edge_state(near(x), theme))
                .unwrap_or_default();
            if one.style.is_empty() {
                border(b)
                    .map(|x| edge_state(far(x), theme))
                    .unwrap_or_default()
            } else {
                one
            }
        }))
    };
    let diagonal = |on: fn(&Border) -> bool| {
        same(seen.cells.iter().map(|&s| {
            border(s)
                .filter(|b| on(b))
                .map(|b| edge_state(&b.diagonal, theme))
                .unwrap_or_default()
        }))
    };
    let normal = styles.fonts.first().cloned().unwrap_or_default();
    RangeFormat {
        num_fmt: same(
            xfs.iter()
                .map(|x| format_code(styles, x.num_fmt_id, locale)),
        ),
        font_name: same(
            fonts
                .iter()
                .map(|f| f.name.clone().unwrap_or_else(|| "Calibri".into())),
        ),
        font_size: same(fonts.iter().map(|f| f.size.unwrap_or(11.0))),
        bold: same(fonts.iter().map(|f| f.bold)),
        italic: same(fonts.iter().map(|f| f.italic)),
        underline: same(
            fonts
                .iter()
                .map(|f| f.underline.clone().unwrap_or_else(|| "none".into())),
        ),
        strike: same(fonts.iter().map(|f| f.strike)),
        vert_align: same(
            fonts
                .iter()
                .map(|f| f.vert_align.clone().unwrap_or_else(|| "baseline".into())),
        ),
        font_color: same(fonts.iter().map(|f| hex_of(f.color.as_ref(), theme))),
        fill: same(
            xfs.iter()
                .map(|x| fill_state(styles.fills.get(x.fill_id as usize), theme)),
        ),
        h_align: same(aligns.iter().map(|a| {
            a.horizontal
                .clone()
                .filter(|h| h != "general")
                .unwrap_or_default()
        })),
        v_align: same(aligns.iter().map(|a| {
            a.vertical
                .clone()
                .filter(|v| v != "bottom")
                .unwrap_or_default()
        })),
        wrap: same(aligns.iter().map(|a| a.wrap_text)),
        indent: same(aligns.iter().map(|a| a.indent.unwrap_or(0))),
        rotation: same(aligns.iter().map(|a| a.text_rotation.unwrap_or(0))),
        shrink: same(aligns.iter().map(|a| a.shrink_to_fit)),
        reading_order: same(aligns.iter().map(|a| a.reading_order.unwrap_or(0))),
        justify_last_line: same(aligns.iter().map(|a| a.justify_last_line)),
        locked: prot(|p| p.locked, true),
        formula_hidden: prot(|p| p.hidden, false),
        merged: match seen.merged {
            (true, true) => None,
            (m, _) => Some(m),
        },
        has_rows: !seen.rows.is_empty(),
        has_cols: !seen.cols.is_empty(),
        edges: EdgesState {
            top: line(&seen.top, |b| &b.bottom, |b| &b.top),
            bottom: line(&seen.bottom, |b| &b.bottom, |b| &b.top),
            left: line(&seen.left, |b| &b.right, |b| &b.left),
            right: line(&seen.right, |b| &b.right, |b| &b.left),
            inner_horizontal: line(&seen.rows, |b| &b.bottom, |b| &b.top),
            inner_vertical: line(&seen.cols, |b| &b.right, |b| &b.left),
            diagonal_up: diagonal(|b| b.diagonal_up),
            diagonal_down: diagonal(|b| b.diagonal_down),
        },
        normal_font: (
            normal.name.unwrap_or_else(|| "Calibri".into()),
            normal.size.unwrap_or(11.0),
            hex_of(normal.color.as_ref(), theme),
        ),
        custom_formats: styles.num_fmts.iter().map(|f| f.code.clone()).collect(),
    }
}

/// Lines of one cell to set: top, right, bottom, left, rising and falling diagonal.
type CellLines = [Option<usize>; 6];

fn with_lines(b: &Border, lines: &CellLines, edges: &[BorderEdge]) -> Border {
    let mut b = b.clone();
    let [top, right, bottom, left, up, down] = lines.map(|i| i.and_then(|i| edges.get(i)));
    for (slot, new) in [
        (&mut b.top, top),
        (&mut b.right, right),
        (&mut b.bottom, bottom),
        (&mut b.left, left),
    ] {
        if let Some(e) = new {
            *slot = e.clone();
        }
    }
    // §18.8.4: both diagonals share one line.
    for (on, new) in [(&mut b.diagonal_up, up), (&mut b.diagonal_down, down)] {
        if let Some(e) = new {
            *on = e.style.is_some();
            if *on {
                b.diagonal = e.clone();
            }
        }
    }
    if !b.diagonal_up && !b.diagonal_down {
        b.diagonal = BorderEdge::default();
    }
    b
}

fn set_lines(
    wb: &mut Workbook,
    sheet: usize,
    range: CellRange,
    edges: &[BorderEdge],
    lines: impl Fn(u32, u32) -> CellLines,
) -> bool {
    let Workbook { sheets, styles, .. } = wb;
    let Some(ws) = sheets.get_mut(sheet) else {
        return false;
    };
    let mut memo: HashMap<(u32, CellLines), u32> = HashMap::new();
    restyle_area(ws, range, |old, r, c| {
        let on = lines(r, c);
        if on == [None; 6] {
            return old;
        }
        *memo.entry((old, on)).or_insert_with(|| {
            let mut x = styles.xf(old).cloned().unwrap_or_default();
            let base = styles
                .borders
                .get(x.border_id as usize)
                .cloned()
                .unwrap_or_default();
            let new = with_lines(&base, &on, edges);
            if new == base {
                return old;
            }
            x.border_id = styles.add_border(new);
            x.apply_border = Some(true);
            x.xf_id = x.xf_id.or(Some(0));
            styles.add_xf(x)
        })
    })
}

/// Sets the lines of `range`. A side also belongs to the cells next to the range: their own
/// line there goes, so that the new one (or none) shows.
pub fn set_edges(wb: &mut Workbook, sheet: usize, range: CellRange, specs: &[EdgeSpec]) -> bool {
    if specs.is_empty() {
        return true;
    }
    let edges: Vec<BorderEdge> = specs
        .iter()
        .map(|s| match s.style.as_str() {
            "" | "none" => BorderEdge::default(),
            style => BorderEdge {
                style: Some(style.to_owned()),
                color: Some(color_of(&s.color).unwrap_or(SheetColor {
                    indexed: Some(64),
                    ..SheetColor::default()
                })),
            },
        })
        .chain([BorderEdge::default()])
        .collect();
    let of = |e: EdgeName| specs.iter().rposition(|s| s.edge == e);
    let (top, bottom) = (of(EdgeName::Top), of(EdgeName::Bottom));
    let (left, right) = (of(EdgeName::Left), of(EdgeName::Right));
    let (across, down) = (of(EdgeName::InnerHorizontal), of(EdgeName::InnerVertical));
    let (rise, fall) = (of(EdgeName::DiagonalUp), of(EdgeName::DiagonalDown));
    let (r0, c0, r1, c1) = (
        range.first.row,
        range.first.col,
        range.last.row,
        range.last.col,
    );
    let ok = set_lines(wb, sheet, range, &edges, |r, c| {
        [
            if r == r0 { top } else { across },
            if c == c1 { right } else { down },
            if r == r1 { bottom } else { across },
            if c == c0 { left } else { down },
            rise,
            fall,
        ]
    });
    if !ok {
        return false;
    }
    // The neighbours' sides that face the range.
    let gone = Some(edges.len() - 1);
    let strip = |r0: u32, c0: u32, r1: u32, c1: u32| {
        CellRange::new(
            bo_model::sheet::CellRef::new(r0, c0),
            bo_model::sheet::CellRef::new(r1, c1),
        )
    };
    let used = wb.sheets.get(sheet).map(|ws| used_part(ws, &range));
    let (r1u, c1u) = used.map_or((r1, c1), |u| (u.last.row, u.last.col));
    let mut beside = Vec::new();
    if let (Some(_), Some(r)) = (top, r0.checked_sub(1)) {
        beside.push((strip(r, c0, r, c1u), 2));
    }
    if bottom.is_some() && r1 + 1 < bo_model::sheet::MAX_ROWS {
        beside.push((strip(r1 + 1, c0, r1 + 1, c1u), 0));
    }
    if let (Some(_), Some(c)) = (left, c0.checked_sub(1)) {
        beside.push((strip(r0, c, r1u, c), 1));
    }
    if right.is_some() && c1 + 1 < bo_model::sheet::MAX_COLS {
        beside.push((strip(r0, c1 + 1, r1u, c1 + 1), 3));
    }
    for (cells, side) in beside {
        let mut lines: CellLines = [None; 6];
        lines[side] = gone;
        set_lines(wb, sheet, cells, &edges, |_, _| lines);
    }
    true
}

/// Deletes the own number formats (§18.8.30 `numFmt`) with these codes: cells and styles that
/// used one go back to General (id 0). How many there were.
pub fn drop_number_formats(wb: &mut Workbook, codes: &[String]) -> usize {
    let styles = &mut wb.styles;
    let ids: Vec<u32> = styles
        .num_fmts
        .iter()
        .filter(|f| codes.contains(&f.code))
        .map(|f| f.id)
        .collect();
    styles.num_fmts.retain(|f| !ids.contains(&f.id));
    let used = styles.cell_xfs.iter_mut().chain(&mut styles.cell_style_xfs);
    for xf in used.filter(|x| ids.contains(&x.num_fmt_id)) {
        xf.num_fmt_id = 0;
    }
    ids.len()
}

#[cfg(test)]
#[path = "cell_format_tests.rs"]
mod tests;
