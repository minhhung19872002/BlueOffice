//! Which sheet is shown first and where each one was left: the active cell, the selected range and
//! the cell at the top left (§18.2.30 workbookView `activeTab`, §18.3.1.87 sheetView,
//! §18.3.1.78 selection, §18.3.1.66 pane).

use super::view_cmd::view_mut;
use bo_model::sheet::{
    CellRange, CellRef, PaneState, RawXml, SheetState, SheetView, Workbook, Worksheet,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Where a sheet was left (rows and columns from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// The sheet.
    pub sheet: usize,
    /// The active cell.
    pub active: [u32; 2],
    /// First row and column and last row and column of the selected range.
    pub range: [u32; 4],
    /// The first cell shown that scrolls; `None`: not known.
    #[serde(default)]
    pub top_left: Option<[u32; 2]>,
}

const TAB: &str = "activeTab=\"";

/// The start tag of the first window of the workbook: which unknown element, and its bytes there.
fn window(wb: &Workbook) -> Option<(usize, std::ops::Range<usize>)> {
    wb.unknown.iter().enumerate().find_map(|(k, u)| {
        let from = u
            .xml
            .find("<workbookView")
            .filter(|_| u.xml.starts_with("<bookViews"))?;
        let len = u.xml[from..].find('>')?;
        Some((k, from..from + len))
    })
}

fn active_tab(wb: &Workbook) -> usize {
    let shown = |i: &usize| {
        wb.sheets
            .get(*i)
            .is_some_and(|s| s.state == SheetState::Visible)
    };
    window(wb)
        .and_then(|(k, tag)| {
            let value = wb.unknown[k].xml[tag].split(TAB).nth(1)?;
            value.split('"').next()?.trim().parse().ok()
        })
        .filter(shown)
        .or_else(|| (0..wb.sheets.len()).find(shown))
        .unwrap_or(0)
}

fn set_active_tab(wb: &mut Workbook, active: usize) {
    let Some((k, tag)) = window(wb) else {
        if active > 0 {
            wb.unknown.push(RawXml {
                after: "workbookProtection".into(),
                xml: format!("<bookViews><workbookView {TAB}{active}\"/></bookViews>"),
            });
        }
        return;
    };
    let xml = &mut wb.unknown[k].xml;
    let old = &xml[tag.clone()];
    let new = match old.split_once(TAB) {
        Some((before, rest)) => {
            let after = rest.split_once('"').map_or("", |r| r.1);
            format!("{before}{TAB}{active}\"{after}")
        }
        None => format!(
            "<workbookView {TAB}{active}\"{}",
            &old["<workbookView".len()..]
        ),
    };
    xml.replace_range(tag, &new);
}

/// The pane with the active cell; `None`: the sheet has no panes.
fn active_pane(v: &SheetView) -> Option<&str> {
    let pane = v.pane.as_ref()?;
    Some(pane.active_pane.as_deref().unwrap_or("topLeft"))
}

fn attr<'a>(selection: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = selection.iter().find(|(k, _)| k == name);
    found.map(|(_, v)| v.as_str())
}

/// The selection of the active pane, by its number.
fn selection(v: &SheetView) -> Option<usize> {
    let pane = active_pane(v).unwrap_or("topLeft");
    let own = |s: &Vec<(String, String)>| attr(s, "pane").unwrap_or("topLeft") == pane;
    v.selections.iter().position(own)
}

fn place(sheet: usize, ws: &Worksheet) -> Place {
    let inside = |c: &CellRef| c.row < super::MAX_ROWS && c.col < super::MAX_COLS;
    let cell = |t: &str| CellRef::parse(t).filter(inside);
    let mut out = Place {
        sheet,
        active: [0; 2],
        range: [0; 4],
        top_left: Some([0; 2]),
    };
    let Some(v) = ws.views.first() else {
        return out;
    };
    if let Some(s) = selection(v).map(|k| &v.selections[k]) {
        let sqref = attr(s, "sqref").unwrap_or_default();
        let ranges: Vec<CellRange> = (sqref.split_whitespace())
            .filter_map(CellRange::parse)
            .filter(|r| inside(&r.first) && inside(&r.last))
            .collect();
        let active = attr(s, "activeCell").and_then(cell);
        let active = active.or_else(|| ranges.first().map(|r| r.first));
        if let Some(a) = active {
            let holds = |r: &&CellRange| {
                (r.first.row..=r.last.row).contains(&a.row)
                    && (r.first.col..=r.last.col).contains(&a.col)
            };
            let r = ranges.iter().find(holds);
            let r = r.copied().unwrap_or(CellRange::new(a, a));
            out.active = [a.row, a.col];
            out.range = [r.first.row, r.first.col, r.last.row, r.last.col];
        }
    }
    let frozen = v.pane.as_ref().filter(|p| p.state != PaneState::Split);
    let corner = match frozen {
        Some(p) => p.top_left_cell.as_deref(),
        None => v.top_left_cell.as_deref(),
    };
    if let Some(c) = corner.and_then(cell) {
        out.top_left = Some([c.row, c.col]);
    }
    out
}

/// See [`super::view_cmd::ViewCommand::Places`].
pub(super) fn places(wb: &Workbook) -> Value {
    let sheets: Vec<Value> = (wb.sheets.iter().enumerate())
        .map(|(i, ws)| {
            let p = place(i, ws);
            json!({ "active": p.active, "range": p.range, "topLeft": p.top_left })
        })
        .collect();
    // §18.3.1.87 sheetView@tabSelected: several sheets were left selected together.
    let active = active_tab(wb);
    let chosen = |ws: &Worksheet| {
        ws.state == bo_model::sheet::SheetState::Visible
            && ws.views.first().is_some_and(|v| v.tab_selected)
    };
    let mut group: Vec<usize> = (wb.sheets.iter().enumerate())
        .filter(|(_, ws)| chosen(ws))
        .map(|(i, _)| i)
        .collect();
    if group.len() < 2 || !group.contains(&active) {
        group.clear();
    }
    json!({ "active": active, "sheets": sheets, "group": group })
}

/// See [`super::view_cmd::ViewCommand::SetPlaces`]. A place that is the one in the file changes
/// nothing, so that a selection of several ranges stays as it is.
pub(super) fn set_places(wb: &mut Workbook, active: usize, group: &[usize], list: &[Place]) {
    let was: Vec<usize> = (places(wb)["group"].as_array().into_iter().flatten())
        .filter_map(|v| v.as_u64()?.try_into().ok())
        .collect();
    if active < wb.sheets.len() && (active != active_tab(wb) || was != group) {
        set_active_tab(wb, active);
        for (i, ws) in wb.sheets.iter_mut().enumerate() {
            if i == active || group.contains(&i) {
                view_mut(ws).tab_selected = true;
            } else if let Some(v) = ws.views.first_mut() {
                v.tab_selected = false;
            }
        }
    }
    for p in list {
        let Some(ws) = wb.sheets.get_mut(p.sheet) else {
            continue;
        };
        let was = place(p.sheet, ws);
        if was == *p {
            continue;
        }
        let v = view_mut(ws);
        if (was.active, was.range) != (p.active, p.range) {
            let a = CellRef::new(p.active[0], p.active[1]);
            let [r0, c0, r1, c1] = p.range;
            let range = CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1));
            let mut s = Vec::new();
            if let Some(pane) = active_pane(v).filter(|p| *p != "topLeft") {
                s.push(("pane".to_owned(), pane.to_owned()));
            }
            s.push(("activeCell".to_owned(), a.to_string()));
            s.push(("sqref".to_owned(), range.to_string()));
            match selection(v) {
                Some(k) => v.selections[k] = s,
                None => v.selections.push(s),
            }
        }
        if let Some([row, col]) = p.top_left.filter(|c| was.top_left != Some(*c)) {
            let corner = CellRef::new(row, col);
            let frozen = v.pane.as_mut().filter(|p| p.state != PaneState::Split);
            match frozen {
                Some(pane) => pane.top_left_cell = Some(corner.to_string()),
                None => v.top_left_cell = ((row, col) != (0, 0)).then(|| corner.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Workbook {
        Workbook {
            sheets: ["A", "B", "C"].map(Worksheet::new).to_vec(),
            ..Workbook::default()
        }
    }

    #[test]
    fn a_new_place_comes_back() {
        let mut wb = book();
        let p = Place {
            sheet: 1,
            active: [4, 2],
            range: [3, 1, 6, 2],
            top_left: Some([2, 0]),
        };
        set_places(&mut wb, 1, &[], &[p]);
        assert_eq!(place(1, &wb.sheets[1]), p);
        assert_eq!(active_tab(&wb), 1);
        assert!(wb.sheets[1].views[0].tab_selected);
        // Back to the first one, in the window that is there now.
        set_places(&mut wb, 0, &[], &[]);
        assert_eq!(active_tab(&wb), 0);
        assert!(!wb.sheets[1].views[0].tab_selected);
        // Under frozen rows the place is that of the lower pane.
        wb.sheets[2].views = vec![SheetView {
            pane: Some(bo_model::sheet::Pane {
                y_split: 1.0,
                top_left_cell: Some("A2".into()),
                active_pane: Some("bottomLeft".into()),
                state: PaneState::Frozen,
                ..bo_model::sheet::Pane::default()
            }),
            ..SheetView::default()
        }];
        let p = Place {
            sheet: 2,
            top_left: Some([9, 0]),
            ..p
        };
        set_places(&mut wb, 0, &[], &[p]);
        assert_eq!(place(2, &wb.sheets[2]), p);
        let v = &wb.sheets[2].views[0];
        assert_eq!(attr(&v.selections[0], "pane"), Some("bottomLeft"));
        assert_eq!(v.top_left_cell, None);
    }

    #[test]
    fn the_window_of_the_file_is_kept() {
        let mut wb = book();
        let xml = r#"<bookViews><workbookView xWindow="1" activeTab="2" firstSheet="1"/><workbookView activeTab="1"/></bookViews>"#;
        wb.unknown.push(RawXml {
            after: String::new(),
            xml: xml.into(),
        });
        assert_eq!(active_tab(&wb), 2);
        set_places(&mut wb, 1, &[], &[]);
        assert_eq!(wb.unknown[0].xml, xml.replacen("\"2\"", "\"1\"", 1));
        // A hidden sheet, or one that is not there, is not shown first.
        wb.sheets[1].state = SheetState::Hidden;
        assert_eq!(active_tab(&wb), 0);
        wb.unknown[0].xml = "<bookViews><workbookView xWindow=\"1\"/></bookViews>".into();
        set_places(&mut wb, 2, &[], &[]);
        assert_eq!(active_tab(&wb), 2);
        assert!(wb.unknown[0].xml.contains("xWindow=\"1\""));
    }

    #[test]
    fn several_ranges_stay_when_nothing_moved() {
        let mut wb = book();
        let old = vec![
            ("activeCell".to_owned(), "C3".to_owned()),
            ("sqref".to_owned(), "A1 C3:D4".to_owned()),
        ];
        wb.sheets[0].views = vec![SheetView {
            selections: vec![old.clone()],
            ..SheetView::default()
        }];
        let p = place(0, &wb.sheets[0]);
        assert_eq!((p.active, p.range), ([2, 2], [2, 2, 3, 3]));
        set_places(&mut wb, 0, &[], &[p]);
        assert_eq!(wb.sheets[0].views[0].selections, vec![old]);
    }

    #[test]
    fn sheets_selected_together_come_back() {
        let mut wb = book();
        set_places(&mut wb, 2, &[1, 2], &[]);
        assert_eq!(places(&wb)["group"], serde_json::json!([1, 2]));
        assert!(!wb.sheets[0].views.first().is_some_and(|v| v.tab_selected));
        set_places(&mut wb, 2, &[], &[]);
        assert_eq!(places(&wb)["group"], serde_json::json!([]));
        assert!(wb.sheets[2].views[0].tab_selected);
    }
}
