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
