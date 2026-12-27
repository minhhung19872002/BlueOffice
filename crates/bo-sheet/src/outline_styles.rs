//! Styles of outline summaries: the built-in cell styles `RowLevel_n` and `ColLevel_n`
//! (ECMA-376 Part 1, §18.8.7 `cellStyle`: `builtinId` 1 and 2 with `iLevel`) and the
//! "automatic styles" switch of a sheet (§18.3.1.61 `outlinePr/@applyStyles`).

use crate::outline::{outline_groups, OutlineGroup, MAX_LEVEL};
use crate::style_area::style_at;
use bo_model::sheet::{CellRange, CellStyle, CellXf, Stylesheet, Workbook, Worksheet};
use std::collections::{BTreeMap, HashMap};

const APPLY: &str = "applyStyles";

/// Whether new groups of the sheet style their summaries (§18.3.1.61 `applyStyles`).
#[must_use]
pub fn automatic(ws: &Worksheet) -> bool {
    (ws.props.outline_attrs.iter()).any(|(k, v)| k == APPLY && (v == "1" || v == "true"))
}

/// Turns the automatic styles on or off.
pub fn set_automatic(ws: &mut Worksheet, on: bool) {
    ws.props.outline_attrs.retain(|(k, _)| k != APPLY);
    if on {
        ws.props.outline_attrs.push((APPLY.into(), "1".into()));
        ws.props.present = true;
    }
}

/// The cell style of a level (1 = outermost), made on first use: the look of `Normal`, the
/// first level bold, the second italic. Answers its `cellStyleXfs` index.
fn level_style(styles: &mut Stylesheet, rows: bool, level: u8) -> u32 {
    let id = if rows { 1 } else { 2 };
    let i_level = u32::from(level) - 1;
    let known = |s: &&CellStyle| s.builtin_id == Some(id) && s.i_level.unwrap_or(0) == i_level;
    if let Some(s) = styles.cell_styles.iter().find(known) {
        return s.xf_id;
    }
    let normal = (styles.cell_styles.iter())
        .find(|s| s.builtin_id == Some(0))
        .and_then(|s| styles.cell_style_xfs.get(s.xf_id as usize));
    let base = normal.cloned().unwrap_or_default();
    let mut font = (styles.fonts.get(base.font_id as usize))
        .cloned()
        .unwrap_or_default();
    font.bold |= level == 1;
    font.italic |= level == 2;
    let font_id = styles.add_font(font);
    // Only the font belongs to these styles.
    styles.cell_style_xfs.push(CellXf {
        font_id,
        ..CellXf::default()
    });
    let xf_id = u32::try_from(styles.cell_style_xfs.len() - 1).unwrap_or(0);
    styles.cell_styles.push(CellStyle {
        name: format!("{}Level_{level}", if rows { "Row" } else { "Col" }),
        xf_id,
        builtin_id: Some(id),
        i_level: Some(i_level),
        ..CellStyle::default()
    });
    xf_id
}

/// Summary line → level of the outermost group it sums up.
fn summaries(groups: &[OutlineGroup], from: u32, to: u32) -> BTreeMap<u32, u8> {
    let mut out = BTreeMap::new();
    for g in groups {
        if let Some(at) = g.summary.filter(|at| (from..=to).contains(at)) {
            let level = out.entry(at).or_insert(MAX_LEVEL);
            *level = g.level.min(*level);
        }
    }
    out
}

/// Styles the summary rows and columns of the outline inside `range` and the used cells
/// (`None`: all used cells): the outer level wins where both meet, the row at the same level,
/// as measured. Answers whether a cell changed.
pub fn apply(wb: &mut Workbook, sheet: usize, range: Option<CellRange>) -> bool {
    let Workbook { sheets, styles, .. } = wb;
    let Some(ws) = sheets.get_mut(sheet) else {
        return false;
    };
    let Some(used) = ws.used_range() else {
        return false;
    };
    let area = range.unwrap_or(used);
    let (r0, r1) = (
        area.first.row.max(used.first.row),
        area.last.row.min(used.last.row),
    );
    let (c0, c1) = (
        area.first.col.max(used.first.col),
        area.last.col.min(used.last.col),
    );
    let groups = |rows: bool, after: Option<bool>| {
        outline_groups(ws, rows, after != Some(false), usize::MAX)
    };
    let rows = summaries(&groups(true, ws.props.summary_below), r0, r1);
    let cols = summaries(&groups(false, ws.props.summary_right), c0, c1);
    let mut wanted: BTreeMap<(u32, u32), (bool, u8)> = BTreeMap::new();
    for (&c, &level) in &cols {
        for r in r0..=r1 {
            wanted.insert((r, c), (false, level));
        }
    }
    for (&r, &level) in &rows {
        for c in c0..=c1 {
            if cols.get(&c).is_none_or(|&other| level <= other) {
                wanted.insert((r, c), (true, level));
            }
        }
    }
    let mut made: HashMap<(u32, bool, u8), u32> = HashMap::new();
    let mut changed = false;
    for ((r, c), (rows, level)) in wanted {
        let old = style_at(ws, r, c);
        let new = *made.entry((old, rows, level)).or_insert_with(|| {
            let xf_id = level_style(styles, rows, level);
            let font_id = (styles.cell_style_xfs.get(xf_id as usize)).map_or(0, |x| x.font_id);
            let xf = styles.xf(old).cloned().unwrap_or_default();
            styles.add_xf(CellXf {
                font_id,
                xf_id: Some(xf_id),
                apply_font: Some(true),
                ..xf
            })
        });
        if new != old {
            ws.cells.entry((r, c)).or_default().style = new;
            changed = true;
        }
    }
    changed
}
