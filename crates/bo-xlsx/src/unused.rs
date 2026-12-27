//! What a workbook used when it was read and uses no more is left out of the saved file
//! ([`bo_opc::links`]). Relationships do not tell it for the parts of the workbook as a whole:
//! the workbook names its pivot, slicer and timeline caches, and the list of pictures in cells
//! names every picture, also when no sheet uses them.

use crate::richdata;
use crate::slicer::{drop_workbook_part, opaque_text};
use crate::xmlpatch::index;
use crate::Result;
use bo_model::sheet::Workbook;
use bo_opc::{links, Package};
use std::collections::BTreeSet;

/// The slicer and timeline caches of the workbook, by part.
fn filter_caches(wb: &Workbook) -> impl Iterator<Item = &String> {
    (wb.opaque.workbook_rels.iter())
        .filter(|r| {
            let kind = r.rel_type.rsplit('/').next().unwrap_or_default();
            !r.external && matches!(kind, "slicerCache" | "timelineCache")
        })
        .map(|r| &r.target)
}

/// Caches no sheet uses and pictures no cell shows, by the names [`without`] knows.
fn loose(wb: &Workbook) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = richdata::dead(wb);
    let used: BTreeSet<&String> = (wb.sheets.iter())
        .flat_map(|s| {
            let slicers = s.slicers.iter().map(|x| &x.cache_part);
            slicers.chain(s.timelines.iter().map(|x| &x.cache_part))
        })
        .collect();
    let mut filters = String::new();
    for part in filter_caches(wb) {
        if used.contains(part) {
            filters.push_str(&opaque_text(wb, part).unwrap_or_default());
        } else {
            out.insert(format!("part:{part}"));
        }
    }
    let shown: BTreeSet<u32> = (wb.sheets.iter())
        .flat_map(|s| s.pivots.iter().map(|p| p.cache_id))
        .collect();
    for c in &wb.pivot_caches {
        // A slicer or timeline names the cache it filters ([MS-XLSX] `pivotCacheId`).
        let filtered = (c.ext_id).is_some_and(|i| filters.contains(&format!("\"{i}\"")));
        if !shown.contains(&c.cache_id) && !filtered {
            out.insert(format!("cache:{}", c.cache_id));
        }
    }
    out
}

/// Names of sheets and ranges: what the extended properties list.
fn titles(wb: &Workbook) -> u64 {
    let sheets: Vec<&String> = wb.sheets.iter().map(|s| &s.name).collect();
    let names: Vec<&String> = wb.defined_names.iter().map(|d| &d.name).collect();
    bo_model::fingerprint(&(sheets, names))
}

/// The first sheet, which the preview shows.
fn first_sheet(wb: &Workbook) -> u64 {
    let ws = wb.sheets.first();
    let shown = ws.map(|s| {
        format!(
            "{} {:?} {:?} {:?}",
            s.name, s.cells, s.charts, s.shape_groups
        )
    });
    bo_model::fingerprint(&shown)
}

/// Keep in mind what the workbook, just read, has unused; `outside` is what
/// [`crate::outside::note`] found.
pub(crate) fn note(wb: &mut Workbook, preview: bool, outside: BTreeSet<String>) {
    let mut loose = loose(wb);
    loose.extend(outside);
    let titles = titles(wb);
    let first = preview.then(|| first_sheet(wb));
    let to = &mut wb.opaque.as_read;
    to.loose = loose;
    to.titles = Some(titles);
    to.preview = first;
}

/// `wb` without the caches and pictures it uses no more; `None` when there are none.
pub(crate) fn without(wb: &Workbook) -> Option<Workbook> {
    let was = &wb.opaque.as_read.loose;
    let gone: BTreeSet<String> = loose(wb).difference(was).cloned().collect();
    if gone.is_empty() {
        return None;
    }
    let mut out = wb.clone();
    for name in &gone {
        if let Some(part) = name.strip_prefix("part:") {
            // The defined name of a slicer cache is its own ([MS-XLSX] slicerCacheDefinition).
            let root = opaque_text(wb, part).and_then(|t| index(t.as_bytes(), part));
            let own = root.and_then(|els| els.first()?.attr("name"));
            out.defined_names.retain(|d| own.as_ref() != Some(&d.name));
            drop_workbook_part(&mut out, part);
        }
    }
    let gone_cache = |id: u32| gone.contains(&format!("cache:{id}"));
    for c in wb.pivot_caches.iter().filter(|c| gone_cache(c.cache_id)) {
        let rels = &mut out.opaque.workbook_rels;
        rels.retain(|r| r.external || c.part.is_empty() || r.target != c.part);
    }
    out.pivot_caches.retain(|c| !gone_cache(c.cache_id));
    richdata::blank(&mut out, &gone);
    Some(out)
}

/// Leave the parts of deleted content, the old preview and the old titles out of `pkg`.
pub(crate) fn leave_out(wb: &Workbook, pkg: &mut Package, workbook: &str) -> Result<()> {
    let was = &wb.opaque.as_read;
    if was.preview.is_some_and(|p| p != first_sheet(wb)) {
        links::drop_preview(pkg)?;
    }
    if was.titles.is_some_and(|t| t != titles(wb)) {
        links::drop_titles(pkg);
    }
    links::drop_unused(was, pkg)?;
    crate::outside::leave_out(&was.loose, pkg, workbook)?;
    Ok(())
}
