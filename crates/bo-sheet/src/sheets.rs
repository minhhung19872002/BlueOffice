//! Whole sheets: the formulas that name a sheet follow when it is renamed or deleted, and
//! the copy of a sheet within its workbook.

use crate::ops::{adjust_formulas_with, adjust_sheet_formulas};
use bo_formula::{format, parse, same_name, ErrorKind, Expr, SheetRef};
use bo_model::sheet::{DefinedName, Workbook, Worksheet};

/// Longest sheet name (ECMA-376 Part 1, §18.2.19 `sheet/@name`).
const NAME_MAX: usize = 31;

/// `text` with every node passed through `f`; `None` when nothing changes.
fn rewrite(text: &str, f: &mut dyn FnMut(Expr) -> Expr) -> Option<String> {
    let expr = parse(text).ok()?;
    let new = expr.map(f);
    (new != expr).then(|| format(&new))
}

/// The sheet qualifier of a node.
fn qualifier(e: &mut Expr) -> Option<&mut SheetRef> {
    match e {
        Expr::Ref(r) => r.sheet.as_mut(),
        Expr::Name { sheet, .. } => sheet.as_mut(),
        _ => None,
    }
}

/// Whether `text` may name sheet `name` (a quick test before parsing).
fn may_name(text: &str, name: &str) -> bool {
    let quoted = name.replace('\'', "''").to_lowercase();
    text.contains('!') && text.to_lowercase().contains(&quoted)
}

/// Formulas, names, charts and rules that name sheet `old` name it `new` (before or after
/// the sheet itself is renamed). Pivot cache sources are the caller's.
pub fn rename_references(wb: &mut Workbook, old: &str, new: &str) {
    adjust_formulas_with(wb, "", &|text, _| {
        // `Sheet1:Sheet3!A1` holds each name too.
        if !may_name(text, old) {
            return None;
        }
        rewrite(text, &mut |mut e| {
            if let Some(q) = qualifier(&mut e) {
                if same_name(&q.first, old) {
                    new.clone_into(&mut q.first);
                }
                if let Some(l) = q.last.as_mut().filter(|l| same_name(l, old)) {
                    new.clone_into(l);
                }
            }
            e
        })
    });
}

/// Before sheet `sheet` is deleted: references to it become `#REF!`, a 3-D reference that
/// ends there ends at the next sheet inside, and the names of the sheet go (§18.2.5
/// `localSheetId` of the later sheets counts down).
pub fn delete_references(wb: &mut Workbook, sheet: usize) {
    let names: Vec<String> = wb.sheets.iter().map(|s| s.name.clone()).collect();
    let Some(gone) = names.get(sheet).cloned() else {
        return;
    };
    let at = |n: &str| names.iter().position(|s| same_name(s, n));
    adjust_formulas_with(wb, "", &|text, _| {
        if !may_name(text, &gone) {
            return None;
        }
        rewrite(text, &mut |mut e| {
            let Some(q) = qualifier(&mut e) else { return e };
            let first = same_name(&q.first, &gone);
            let last = q.last.as_deref().map(|l| same_name(l, &gone));
            match (first, last) {
                (true, None | Some(true)) => return Expr::Error(ErrorKind::Ref),
                (true, Some(false)) => {
                    let end = q.last.as_deref().and_then(at).unwrap_or(sheet);
                    let next = if end > sheet {
                        sheet + 1
                    } else {
                        sheet.saturating_sub(1)
                    };
                    q.first.clone_from(&names[next]);
                }
                (false, Some(true)) => {
                    let start = at(&q.first).unwrap_or(sheet);
                    let next = if start < sheet { sheet - 1 } else { sheet + 1 };
                    q.last = names.get(next).cloned();
                }
                _ => {}
            }
            if q.last.as_deref() == Some(q.first.as_str()) {
                q.last = None;
            }
            e
        })
    });
    let this = u32::try_from(sheet).unwrap_or(u32::MAX);
    wb.defined_names.retain(|d| d.local_sheet != Some(this));
    for d in &mut wb.defined_names {
        if let Some(s) = d.local_sheet.as_mut().filter(|s| **s > this) {
            *s -= 1;
        }
    }
}

/// The name of a copy of sheet `name`: `Name (2)`, or the next free number.
#[must_use]
pub fn copy_name(wb: &Workbook, name: &str) -> String {
    // A copy of a copy counts on from the same name.
    let base = name
        .strip_suffix(')')
        .and_then(|n| n.rsplit_once(" ("))
        .filter(|(b, n)| !b.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        .map_or(name, |(b, _)| b);
    let mut n = 2_usize;
    loop {
        let tail = format!(" ({n})");
        let kept: String = base.chars().take(NAME_MAX - tail.len()).collect();
        let name = format!("{kept}{tail}");
        if wb.sheets.iter().all(|s| !same_name(&s.name, &name)) {
            return name;
        }
        n += 1;
    }
}

/// Raw children of a worksheet without those that point at parts of the file (drawings,
/// VML, controls, OLE objects, slicer lists): these belong to one sheet. The background
/// picture (§18.3.1.67) stays, its image can be shared.
fn own_children(ws: &mut Worksheet) {
    let picture = |x: &str| x.starts_with("<picture ");
    ws.unknown.retain_mut(|x| {
        let linked = |t: &str| t.contains("r:id=\"") || t.contains("r:embed=\"");
        if picture(&x.xml) || !linked(&x.xml) {
            return true;
        }
        if !x.xml.starts_with("<extLst") {
            return false;
        }
        // §18.2.10 extLst: only the extensions that point at parts go.
        let mut out = String::new();
        let mut rest = x.xml.as_str();
        while let Some(a) = rest.find("<ext ") {
            let Some(b) = rest[a..].find("</ext>").map(|b| a + b + 6) else {
                break;
            };
            out.push_str(&rest[..a]);
            if !linked(&rest[a..b]) {
                out.push_str(&rest[a..b]);
            }
            rest = &rest[b..];
        }
        out.push_str(rest);
        x.xml = out;
        x.xml.contains("<ext ")
    });
    let kept: Vec<String> = ws.unknown.iter().map(|x| x.xml.clone()).collect();
    ws.rels.retain(|r| {
        r.rel_type.ends_with("/image")
            && kept
                .iter()
                .any(|x| x.contains(&format!("r:id=\"{}\"", r.id)))
    });
}

/// Adds a copy of sheet `sheet` at the end of the workbook and returns its index. The copy
/// refers to itself where the sheet refers to itself; its tables get names of their own, and
/// workbook names that refer to the sheet are added to the copy as names of that sheet.
///
/// Not copied here: the drawing objects (the engine copies pictures, shapes and charts),
/// slicers, timelines and ActiveX controls. Comments keep their ids (the engine renews
/// those of threads).
#[must_use]
pub fn copy_sheet(wb: &mut Workbook, sheet: usize) -> Option<usize> {
    let source = wb.sheets.get(sheet)?;
    let old = source.name.clone();
    let name = copy_name(wb, &old);
    let mut ws = source.clone();
    name.clone_into(&mut ws.name);
    ws.sheet_id = wb.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0) + 1;
    ws.state = bo_model::sheet::SheetState::Visible;
    for v in &mut ws.views {
        v.tab_selected = false;
    }
    let plain = |n: &str| !n.ends_with(":uid");
    ws.root_attrs.retain(|a| plain(&a.0));
    ws.props.attrs.retain(|a| a.0 != "codeName");
    ws.page_setup.attrs.retain(|a| a.0 != "r:id");
    for dv in &mut ws.data_validations {
        dv.attrs.retain(|a| plain(&a.0));
    }
    own_children(&mut ws);
    ws.charts.clear();
    ws.shape_groups.clear();
    ws.diagrams.clear();
    ws.other_drawings.clear();
    ws.slicers.clear();
    ws.timelines.clear();
    ws.note_shapes.clear();
    ws.form_controls
        .retain(|c| c.kind != bo_model::sheet::FormControlKind::ActiveX);
    for c in &mut ws.form_controls {
        c.shape_id = 0;
        c.ctrl_prop_part.clear();
        c.vml_part.clear();
        c.image_part = None;
        c.dirty = false;
    }
    for p in &mut ws.pivots {
        p.part.clear();
        p.dirty = false;
    }
    // Tables: ids and names are unique in the workbook (§18.5.1.2).
    let mut id = (wb.sheets.iter().flat_map(|s| &s.tables).map(|t| t.id).max()).unwrap_or(0);
    let mut renamed: Vec<(String, String)> = Vec::new();
    for t in &mut ws.tables {
        id += 1;
        t.id = id;
        let base = t.name.trim_end_matches(|c: char| c.is_ascii_digit());
        let base = if base.is_empty() { &t.name } else { base };
        let new = (2..=u32::MAX)
            .map(|n| {
                // `Phu2` is a cell: such a name is refused (§18.5.1.2), so `Phu_2`.
                let name = format!("{base}{n}");
                if crate::table::valid_table_name(&name) {
                    name
                } else {
                    format!("{base}_{n}")
                }
            })
            .find(|n| {
                !crate::table::name_taken(wb, n, None)
                    && renamed.iter().all(|(_, r)| !same_name(r, n))
            })
            .unwrap_or_default();
        renamed.push((t.name.clone(), new.clone()));
        t.name.clone_from(&new);
        t.display_name = new;
        // Not a query's table any more (§18.12): the query fills the one it made.
        t.rels.clear();
        t.attrs
            .retain(|a| plain(&a.0) && !matches!(a.0.as_str(), "tableType" | "connectionId"));
        for c in &mut t.columns {
            c.attrs
                .retain(|a| plain(&a.0) && a.0 != "queryTableFieldId");
        }
    }
    // The copy names itself where the sheet names itself.
    let follow = |text: &str| {
        rewrite(text, &mut |mut e| {
            if let Some(q) = qualifier(&mut e) {
                if q.last.is_none() && same_name(&q.first, &old) {
                    name.clone_into(&mut q.first);
                }
            }
            let table = |n: &str| {
                (renamed.iter())
                    .find(|(o, _)| same_name(o, n))
                    .map(|(_, new)| new.clone())
            };
            match &mut e {
                Expr::Structured(s) => {
                    if let Some(new) = s.table.as_deref().and_then(table) {
                        s.table = Some(new);
                    }
                }
                Expr::Name { sheet: None, name } => {
                    if let Some(new) = table(name) {
                        *name = new;
                    }
                }
                _ => {}
            }
            e
        })
    };
    adjust_sheet_formulas(&mut ws, &|text, _| follow(text));
    for c in &mut ws.form_controls {
        c.dirty = false;
    }
    let index = wb.sheets.len();
    let (from, to) = (u32::try_from(sheet).ok(), u32::try_from(index).ok());
    let mut names: Vec<DefinedName> = (wb.defined_names.iter())
        .filter(|d| d.local_sheet == from)
        .cloned()
        .collect();
    // §18.2.5: a name of the workbook on cells of the sheet names those of the copy there.
    for d in wb.defined_names.iter().filter(|d| d.local_sheet.is_none()) {
        let on_sheet = follow(&d.formula).is_some();
        if on_sheet && names.iter().all(|n| !same_name(&n.name, &d.name)) {
            names.push(d.clone());
        }
    }
    for d in &mut names {
        d.local_sheet = to;
        if let Some(f) = follow(&d.formula) {
            d.formula = f;
        }
    }
    wb.defined_names.extend(names);
    wb.sheets.push(ws);
    Some(index)
}

/// The charts of sheet `sheet`, a copy, that show cells of sheet `old` show those of `new`.
pub fn own_charts(wb: &mut Workbook, sheet: usize, old: &str, new: &str) {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return;
    };
    let mut shown = Worksheet {
        name: new.to_owned(),
        charts: std::mem::take(&mut ws.charts),
        ..Worksheet::default()
    };
    adjust_sheet_formulas(&mut shown, &|text, _| {
        rewrite(text, &mut |mut e| {
            if let Some(q) = qualifier(&mut e) {
                if q.last.is_none() && same_name(&q.first, old) {
                    new.clone_into(&mut q.first);
                }
            }
            e
        })
    });
    ws.charts = shown.charts;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{Cell, CellValue, Formula};

    fn book() -> Workbook {
        let mut wb = Workbook::new();
        wb.sheets[0].name = "Data".into();
        for n in ["Q1", "Q2", "It's"] {
            wb.sheets.push(Worksheet::new(n));
        }
        wb
    }

    fn put(wb: &mut Workbook, sheet: usize, row: u32, text: &str) {
        let mut c = Cell::new(CellValue::Number(0.0));
        c.formula = Some(Formula::normal(text));
        wb.sheets[sheet].set_cell(row, 0, c);
    }

    fn text(wb: &Workbook, sheet: usize, row: u32) -> &str {
        &wb.sheets[sheet].cells[&(row, 0)]
            .formula
            .as_ref()
            .unwrap()
            .text
    }

    #[test]
    fn formulas_follow_a_renamed_sheet() {
        let mut wb = book();
        put(&mut wb, 0, 0, "Q1!A1+SUM(Data:Q1!B2)+\"Q1!A1\"");
        put(&mut wb, 1, 0, "'It''s'!A1+A2");
        rename_references(&mut wb, "q1", "New one");
        assert_eq!(
            text(&wb, 0, 0),
            "'New one'!A1+SUM('Data:New one'!B2)+\"Q1!A1\""
        );
        rename_references(&mut wb, "It's", "Its");
        assert_eq!(text(&wb, 1, 0), "Its!A1+A2");
        // Also where the cells are gone.
        put(&mut wb, 1, 1, "Its!#REF!*2");
        rename_references(&mut wb, "Its", "New one");
        assert_eq!(text(&wb, 1, 1), "'New one'!#REF!*2");
    }

    #[test]
    fn references_to_a_deleted_sheet_are_lost() {
        let mut wb = book();
        put(&mut wb, 0, 0, "Q1!A1+1");
        put(&mut wb, 0, 1, "SUM('Q1:It''s'!A1)");
        put(&mut wb, 0, 2, "SUM(Data:Q1!A1)");
        wb.defined_names = vec![
            DefinedName {
                name: "a".into(),
                formula: "Q1!$A$1".into(),
                local_sheet: Some(1),
                ..DefinedName::default()
            },
            DefinedName {
                name: "b".into(),
                formula: "Q2!$A$1".into(),
                local_sheet: Some(2),
                ..DefinedName::default()
            },
        ];
        delete_references(&mut wb, 1);
        assert_eq!(text(&wb, 0, 0), "#REF!+1");
        assert_eq!(text(&wb, 0, 1), "SUM('Q2:It''s'!A1)");
        assert_eq!(text(&wb, 0, 2), "SUM(Data!A1)");
        assert_eq!(wb.defined_names.len(), 1);
        assert_eq!(wb.defined_names[0].local_sheet, Some(1));
    }

    /// Letter case does not count, in Vietnamese names either: the calculation matches so.
    #[test]
    fn sheet_names_match_in_any_case_with_marks() {
        let mut wb = book();
        wb.sheets[1].name = "Đơn hàng".into();
        put(&mut wb, 0, 0, "'đơn hàng'!A1+'ĐƠN HÀNG'!A2+'Đơn hang'!A3");
        rename_references(&mut wb, "Đơn hàng", "Ấn phẩm");
        wb.sheets[1].name = "Ấn phẩm".into();
        assert_eq!(text(&wb, 0, 0), "'Ấn phẩm'!A1+'Ấn phẩm'!A2+'Đơn hang'!A3");
        put(&mut wb, 0, 1, "SUM('ấn PHẨM'!A1:A3)");
        put(&mut wb, 0, 2, "SUM('Data:ấn phẩm'!A1)");
        delete_references(&mut wb, 1);
        assert_eq!(text(&wb, 0, 1), "SUM(#REF!)");
        assert_eq!(text(&wb, 0, 2), "SUM(Data!A1)");
        wb.sheets.push(Worksheet::new("đơn HÀNG (2)"));
        assert_eq!(copy_name(&wb, "Đơn hàng"), "Đơn hàng (3)");
    }

    #[test]
    fn copies_count_on() {
        let mut wb = book();
        assert_eq!(copy_name(&wb, "Q1"), "Q1 (2)");
        wb.sheets.push(Worksheet::new("q1 (2)"));
        assert_eq!(copy_name(&wb, "Q1 (2)"), "Q1 (3)");
        let long = "x".repeat(31);
        assert_eq!(copy_name(&wb, &long).chars().count(), 31);
    }
}
