//! Copying a sheet within its workbook ([`bo_sheet::sheets::copy_sheet`] and its objects).

use super::cmd::Recalc;
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{SheetKind, Workbook};
use serde_json::{json, Value};
use std::collections::HashMap;

/// New ids for the threads of sheet `sheet`, a copy: they are unique in the workbook
/// ([MS-XLSX] `threadedComment/@id`), and the notes that stand for them name them.
fn renew_threads(wb: &mut Workbook, sheet: usize) {
    let mut taken: Vec<String> = (wb.sheets.iter())
        .flat_map(|s| &s.threaded_comments)
        .map(|c| c.id.clone())
        .collect();
    let ws = &mut wb.sheets[sheet];
    let mut new: HashMap<String, String> = HashMap::new();
    for c in &mut ws.threaded_comments {
        let id = crate::guid::guid(&("copy", &c.id), &|g| taken.iter().any(|t| t == g));
        taken.push(id.clone());
        new.insert(std::mem::replace(&mut c.id, id.clone()), id.clone());
        for (k, m) in c.mentions.iter_mut().enumerate() {
            m.mention_id = crate::guid::guid(&(&id, k), &|g| g == id);
        }
    }
    for c in &mut ws.threaded_comments {
        if let Some(p) = c.parent_id.as_mut() {
            if let Some(id) = new.get(p) {
                p.clone_from(id);
            }
        }
    }
    let author = |a: &mut String| {
        if let Some(id) = a.strip_prefix("tc=").and_then(|t| new.get(t)) {
            *a = format!("tc={id}");
        }
    };
    ws.comments.iter_mut().for_each(|c| author(&mut c.author));
    ws.comment_authors.iter_mut().for_each(author);
}

impl SheetEngine {
    /// Moves the sheets `list` before sheet `before` (or to the end), or copies of them, in
    /// their order and as one undo step: `{ sheets }`, where they are then.
    pub(super) fn arrange_sheets(
        &mut self,
        list: &[usize],
        before: usize,
        copy: bool,
    ) -> Result<Value> {
        let n = self.wb()?.sheets.len();
        let mut list = list.to_vec();
        list.sort_unstable();
        list.dedup();
        if let Some(&i) = list.iter().find(|&&i| i >= n) {
            return Err(EngineError::PageOutOfRange(i));
        }
        let before = before.min(n);
        self.one_step(|e| {
            let mut to = before;
            let mut at = Vec::with_capacity(list.len());
            if copy {
                for &i in &list {
                    // Copies made before it have moved it.
                    let from = if i >= before { i + at.len() } else { i };
                    e.copy_sheet(from, Some(to))?;
                    at.push(to);
                    to += 1;
                }
            } else {
                to -= list.iter().filter(|&&i| i < before).count();
                e.edit(0, Recalc::All, |wb, _| {
                    for (k, &i) in list.iter().enumerate() {
                        // Those before it that went behind it.
                        let from = if i < before { i - k } else { i };
                        let place = if i < before { before - 1 } else { to + k };
                        super::cmd::move_sheet(wb, from, place);
                    }
                    Ok(())
                })?;
                at.extend(to..to + list.len());
            }
            e.invalidate(None);
            Ok(json!({ "sheets": at }))
        })
    }

    /// `copySheet`.
    pub(super) fn copy_sheet(&mut self, sheet: usize, to: Option<usize>) -> Result<Value> {
        let n = self.wb()?.sheets.len();
        let to = to.unwrap_or(n);
        if to > n {
            return Err(EngineError::PageOutOfRange(to));
        }
        if !matches!(self.sheet(sheet)?.kind, SheetKind::Worksheet) {
            return Err(EngineError::Sheet("this sheet cannot be copied".into()));
        }
        self.one_step(|e| {
            e.edit(sheet, Recalc::All, |wb, _| {
                let i = bo_sheet::sheets::copy_sheet(wb, sheet)
                    .ok_or(EngineError::PageOutOfRange(sheet))?;
                renew_threads(wb, i);
                Ok(())
            })?;
            e.invalidate(None);
            e.copy_all_objects(sheet, n)?;
            // The charts of the copy show its own cells.
            let wb = e.wb()?;
            let (old, new) = (wb.sheets[sheet].name.clone(), wb.sheets[n].name.clone());
            if !wb.sheets[n].charts.is_empty() {
                e.edit(n, Recalc::No, |wb, _| {
                    bo_sheet::sheets::own_charts(wb, n, &old, &new);
                    Ok(())
                })?;
            }
            if to < n {
                e.edit(n, Recalc::All, |wb, _| {
                    super::cmd::move_sheet(wb, n, to);
                    Ok(())
                })?;
            }
            e.invalidate(None);
            Ok(json!({ "ok": true, "sheet": to }))
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn book() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        for _ in 1..5 {
            e.add_sheet(None).unwrap();
        }
        e.edit(0, Recalc::No, |wb, _| {
            for (ws, n) in wb.sheets.iter_mut().zip(["A", "B", "C", "D", "E"]) {
                ws.name = n.into();
            }
            Ok(())
        })
        .unwrap();
        e
    }

    fn names(e: &SheetEngine) -> String {
        let wb = e.workbook().unwrap();
        wb.sheets
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    #[test]
    fn several_sheets_move_together() {
        for (list, before, order, at) in [
            (vec![0, 2], 5, "B,D,E,A,C", [3, 4]),
            (vec![2, 4], 0, "C,E,A,B,D", [0, 1]),
            (vec![0, 3], 2, "B,A,D,C,E", [1, 2]),
            (vec![3, 0], 1, "A,D,B,C,E", [0, 1]),
        ] {
            let mut e = book();
            let cmd = json!({ "cmd": "arrangeSheets", "sheets": list, "before": before });
            let r: Value = serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap();
            assert_eq!((names(&e).as_str(), &r["sheets"]), (order, &json!(at)));
            e.undo().unwrap();
            assert_eq!(names(&e), "A,B,C,D,E");
        }
    }

    #[test]
    fn several_sheets_are_copied_together() {
        // As the reference names and places them (measured black-box).
        let mut e = book();
        let cmd = json!({ "cmd": "arrangeSheets", "sheets": [0, 2], "before": 1, "copy": true });
        let r: Value = serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap();
        assert_eq!(names(&e), "A,A (2),C (2),B,C,D,E");
        assert_eq!(r["sheets"], json!([1, 2]));
        e.undo().unwrap();
        assert_eq!(names(&e), "A,B,C,D,E");
    }
}
