//! [`Workbook`] → `.xlsx`.

use crate::styles::{write_color, write_font, write_styles, SML_NS};
use crate::xml::{
    a, a_opt, a_optb, a_optf, a_raw, a_true, emit_ordered, emit_unknown, fmt_f64, needs_preserve,
    xstring_encode,
};
use crate::{
    Result, CT_COMMENTS, CT_SHARED_STRINGS, CT_STYLES, CT_TABLE, CT_WORKBOOK, CT_WORKSHEET,
    REL_COMMENTS, REL_HYPERLINK, REL_SHARED_STRINGS, REL_TABLE, REL_WORKSHEET, SHEET_SCHEMA,
    TABLE_SCHEMA, WORKBOOK_SCHEMA,
};
use bo_model::sheet::{
    sqref_to_string, Cell, CellRange, CellRef, CellValue, CfRule, Cfvo, Comment, DefinedName,
    FormulaKind, OpaqueRel, PaneState, RawAttr, SheetKind, SheetState, Table, TextRun, Workbook,
    Worksheet,
};
use bo_opc::xml::escape;
use bo_opc::{ContentTypes, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT, REL_STYLES};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Write the root element's attributes: the SpreadsheetML default namespace (and
/// the relationships namespace when `need_r`), then every preserved attribute.
pub(crate) fn root_attrs(out: &mut String, attrs: &[RawAttr], need_r: bool) {
    a(out, "xmlns", SML_NS);
    if need_r {
        a(out, "xmlns:r", R_NS);
    }
    for (k, v) in attrs {
        if k == "xmlns" || (need_r && k == "xmlns:r") {
            continue;
        }
        a(out, k, v);
    }
}

/// Allocates relationship ids that do not collide with preserved ones.
pub(crate) struct RelIds {
    used: HashSet<String>,
    next: u32,
}

impl RelIds {
    pub(crate) fn new(preserved: &[OpaqueRel]) -> Self {
        RelIds {
            used: preserved.iter().map(|r| r.id.clone()).collect(),
            next: 1,
        }
    }

    pub(crate) fn alloc(&mut self) -> String {
        loop {
            let id = format!("rId{}", self.next);
            self.next += 1;
            if self.used.insert(id.clone()) {
                return id;
            }
        }
    }
}

/// Relative reference from `source` part to absolute part `target` (§9.3 Part 2).
pub(crate) fn relative_target(source: &str, target: &str) -> String {
    let src_dir: Vec<&str> = source
        .rsplit_once('/')
        .map_or("", |(d, _)| d)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let tgt: Vec<&str> = target.split('/').filter(|s| !s.is_empty()).collect();
    let (tgt_dir, file) = match tgt.split_last() {
        Some((f, d)) => (d, *f),
        None => return target.to_owned(),
    };
    let common = src_dir
        .iter()
        .zip(tgt_dir.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<&str> = vec![".."; src_dir.len() - common];
    parts.extend_from_slice(&tgt_dir[common..]);
    parts.push(file);
    parts.join("/")
}

pub(crate) fn to_rels(source: &str, opaque: &[OpaqueRel]) -> Vec<Relationship> {
    opaque
        .iter()
        .map(|r| Relationship {
            id: r.id.clone(),
            rel_type: r.rel_type.clone(),
            target: if r.external {
                r.target.clone()
            } else {
                relative_target(source, &r.target)
            },
            mode: if r.external {
                TargetMode::External
            } else {
                TargetMode::Internal
            },
        })
        .collect()
}

/// Part 1, §15.2.12.3 extended properties part.
const REL_EXTENDED_PROPERTIES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const CT_EXTENDED_PROPERTIES: &str =
    "application/vnd.openxmlformats-officedocument.extended-properties+xml";

/// Generates part names that do not collide with preserved parts.
pub(crate) struct Names {
    used: HashSet<String>,
}

impl Names {
    pub(crate) fn fresh(&mut self, f: impl Fn(u32) -> String) -> String {
        let mut n = 1;
        loop {
            let name = f(n);
            if self.used.insert(name.to_ascii_lowercase()) {
                return name;
            }
            n += 1;
        }
    }
}

/// Serialize a workbook to `.xlsx` bytes.
///
/// Opaque parts and relationships captured by the reader are written back
/// unchanged; workbook, sheets, styles, shared strings, tables and comments are
/// regenerated from the model. The calculation chain is not written.
pub fn write_xlsx(wb: &Workbook) -> Result<Vec<u8>> {
    write_xlsx_with_app(wb, None)
}

/// [`write_xlsx`] with `app` as the content of the extended properties part (ECMA-376 Part 1,
/// §15.2.12.3), added when the workbook has none; `None` keeps the part as it is.
pub fn write_xlsx_with_app(wb: &Workbook, app: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let cleaned = crate::unused::without(wb);
    let wb = cleaned.as_ref().unwrap_or(wb);
    let mut names = Names {
        used: wb
            .opaque
            .parts
            .iter()
            .map(|p| p.name.to_ascii_lowercase())
            .collect(),
    };
    let mut out_parts: Vec<(String, Option<String>, Vec<u8>)> = Vec::new();
    // Opaque parts rewritten because a chart was edited or added.
    let mut overrides: HashMap<String, Vec<u8>> = HashMap::new();
    // Opaque parts left out (e.g. the control properties part of a deleted form control).
    let mut dropped: HashSet<String> = HashSet::new();
    // Next free VML shape-id block for new legacy drawings.
    let mut vml_block = crate::formctl::first_free_block(&wb.opaque.parts);
    let wb_path = names.fresh(|n| {
        if n == 1 {
            "/xl/workbook.xml".into()
        } else {
            format!("/xl/workbook{n}.xml")
        }
    });

    // Package relationships.
    let mut pkg_ids = RelIds::new(&wb.opaque.package_rels);
    let mut pkg_rels = to_rels("/", &wb.opaque.package_rels);
    pkg_rels.insert(
        0,
        Relationship {
            id: pkg_ids.alloc(),
            rel_type: REL_OFFICE_DOCUMENT.into(),
            target: wb_path.trim_start_matches('/').into(),
            mode: TargetMode::Internal,
        },
    );

    if let Some(xml) = app {
        let rel = (wb.opaque.package_rels.iter())
            .find(|r| r.rel_type.ends_with("/extended-properties") && !r.external);
        let part = rel.and_then(|r| {
            (wb.opaque.parts.iter()).find(|p| p.name.eq_ignore_ascii_case(&r.target))
        });
        if let Some(p) = part {
            overrides.insert(p.name.clone(), xml);
        } else if rel.is_none() {
            let name = names.fresh(|n| match n {
                1 => "/docProps/app.xml".into(),
                n => format!("/docProps/app{n}.xml"),
            });
            pkg_rels.push(Relationship {
                id: pkg_ids.alloc(),
                rel_type: REL_EXTENDED_PROPERTIES.into(),
                target: name.trim_start_matches('/').into(),
                mode: TargetMode::Internal,
            });
            out_parts.push((name, Some(CT_EXTENDED_PROPERTIES.into()), xml));
        }
    }

    // Workbook relationships.
    let mut wb_ids = RelIds::new(&wb.opaque.workbook_rels);
    let mut wb_rels = to_rels(&wb_path, &wb.opaque.workbook_rels);
    let mut sst = SharedStrings::default();

    // Unique sheet ids (§18.2.19: sheetId must be unique).
    let mut seen_ids = BTreeSet::new();
    let max_id = wb.sheets.iter().map(|s| s.sheet_id).max().unwrap_or(0);
    let mut next_id = max_id + 1;
    let mut sheet_ids = Vec::with_capacity(wb.sheets.len());
    for s in &wb.sheets {
        let id = if s.sheet_id == 0 || !seen_ids.insert(s.sheet_id) {
            next_id += 1;
            next_id - 1
        } else {
            s.sheet_id
        };
        sheet_ids.push(id);
    }

    // Pivot caches (§18.10): new and refreshed caches get regenerated parts.
    let (cache_rids, cache_parts) = write_pivot_caches(
        wb,
        &wb_path,
        &mut names,
        &mut wb_ids,
        &mut wb_rels,
        &mut out_parts,
        &mut overrides,
    );

    // [MS-XLSX] pictures placed in cells since reading: rich values and their `vm`.
    let new_vms = crate::richdata::write_new(
        wb,
        &mut crate::richdata::WriteCtx {
            wb_path: &wb_path,
            names: &mut names,
            wb_ids: &mut wb_ids,
            wb_rels: &mut wb_rels,
            out_parts: &mut out_parts,
            overrides: &mut overrides,
        },
    );

    // [MS-XLSX] dynamic array formulas entered since reading: their cell metadata `cm`.
    let ranges = crate::implicit::ranges(wb);
    let changed = crate::implicit::changed(wb, &ranges);
    let new_cms = crate::richdata::write_dynamic(
        wb,
        &changed,
        &mut crate::richdata::WriteCtx {
            wb_path: &wb_path,
            names: &mut names,
            wb_ids: &mut wb_ids,
            wb_rels: &mut wb_rels,
            out_parts: &mut out_parts,
            overrides: &mut overrides,
        },
    );

    let mut sheet_rel_ids = Vec::with_capacity(wb.sheets.len());
    // Slicer caches created for new slicers ([MS-XLSX] slicer parts).
    let mut slicer_caches: Vec<(String, bool)> = Vec::new();
    // Timeline caches created for new timelines ([MS-XLSX] timeline parts).
    let mut timeline_caches: Vec<String> = Vec::new();
    let pivot_refs = crate::slicer::PivotRefs {
        wb,
        sheet_ids: &sheet_ids,
    };
    let all_tables: Vec<&Table> = wb.sheets.iter().flat_map(|s| s.tables.iter()).collect();
    for (si, ws) in wb.sheets.iter().enumerate() {
        let with_vms;
        let ws = if (new_vms.keys())
            .chain(new_cms.keys())
            .chain(changed.keys())
            .any(|k| k.0 == si)
        {
            let mut copy = ws.clone();
            for (&(_, r, c), &vm) in new_vms.iter().filter(|(k, _)| k.0 == si) {
                if let Some(cell) = copy.cells.get_mut(&(r, c)) {
                    cell.vm = Some(vm);
                }
            }
            for (&(_, r, c), saved) in changed.range((si, 0, 0)..(si + 1, 0, 0)) {
                if let Some(f) = (copy.cells.get_mut(&(r, c))).and_then(|c| c.formula.as_mut()) {
                    crate::implicit::apply(f, (r, c), saved);
                }
            }
            for (&(_, r, c), &cm) in new_cms.iter().filter(|(k, _)| k.0 == si) {
                if let Some(cell) = copy.cells.get_mut(&(r, c)) {
                    cell.cm = Some(cm);
                }
            }
            with_vms = copy;
            &with_vms
        } else {
            ws
        };
        let rid = wb_ids.alloc();
        match &ws.kind {
            SheetKind::Worksheet => {
                let path = names.fresh(|n| format!("/xl/worksheets/sheet{n}.xml"));
                let mut ids = RelIds::new(&ws.rels);
                let mut rels = to_rels(&path, &ws.rels);
                // Hyperlinks with external targets (§18.3.1.47 r:id).
                let mut link_ids = Vec::new();
                for h in &ws.hyperlinks {
                    link_ids.push(h.target.as_ref().map(|t| {
                        let id = ids.alloc();
                        rels.push(Relationship {
                            id: id.clone(),
                            rel_type: REL_HYPERLINK.into(),
                            target: t.clone(),
                            mode: TargetMode::External,
                        });
                        id
                    }));
                }
                // Tables (§18.5).
                let mut table_rids = Vec::new();
                for t in &ws.tables {
                    let tpath = names.fresh(|n| format!("/xl/tables/table{n}.xml"));
                    let id = ids.alloc();
                    rels.push(Relationship {
                        id: id.clone(),
                        rel_type: REL_TABLE.into(),
                        target: relative_target(&path, &tpath),
                        mode: TargetMode::Internal,
                    });
                    table_rids.push(id);
                    if !t.rels.is_empty() {
                        out_parts.push((
                            bo_opc::rels_part_name(&tpath),
                            None,
                            bo_opc_rels_xml(&to_rels(&tpath, &t.rels)).into_bytes(),
                        ));
                    }
                    let saved = crate::implicit::table(t, &ranges);
                    let xml = table_xml(saved.as_ref().unwrap_or(t));
                    out_parts.push((tpath, Some(CT_TABLE.into()), xml.into_bytes()));
                }
                // Comments (§18.7).
                if !ws.comments.is_empty() {
                    let cpath = names.fresh(|n| format!("/xl/comments{n}.xml"));
                    rels.push(Relationship {
                        id: ids.alloc(),
                        rel_type: REL_COMMENTS.into(),
                        target: relative_target(&path, &cpath),
                        mode: TargetMode::Internal,
                    });
                    out_parts.push((
                        cpath,
                        Some(CT_COMMENTS.into()),
                        comments_xml(&ws.comments, &ws.comment_authors).into_bytes(),
                    ));
                }
                // Threaded comments ([MS-XLSX] threaded comments part).
                if !ws.threaded_comments.is_empty() {
                    let tpath =
                        names.fresh(|n| format!("/xl/threadedComments/threadedComment{n}.xml"));
                    rels.push(Relationship {
                        id: ids.alloc(),
                        rel_type: crate::threaded::REL_THREADED.into(),
                        target: relative_target(&path, &tpath),
                        mode: TargetMode::Internal,
                    });
                    out_parts.push((
                        tpath,
                        Some(crate::threaded::CT_THREADED.into()),
                        crate::threaded::threaded_xml(&ws.threaded_comments).into_bytes(),
                    ));
                }
                // New slicers: cache parts, the slicers part and their drawing frames.
                let new_slicers = {
                    let mut fresh = |p: &str| names.fresh(|n| format!("{p}{n}.xml"));
                    let mut alloc = || ids.alloc();
                    crate::slicer::write_new(
                        ws,
                        &all_tables,
                        &pivot_refs,
                        &path,
                        &mut fresh,
                        &mut alloc,
                        &mut rels,
                        &mut out_parts,
                    )
                };
                // New timelines: cache parts, the timelines part and their drawing frames.
                let new_timelines = {
                    let mut fresh = |p: &str| names.fresh(|n| format!("{p}{n}.xml"));
                    let mut alloc = || ids.alloc();
                    crate::timeline::write_new(
                        ws,
                        &pivot_refs,
                        &path,
                        &mut fresh,
                        &mut alloc,
                        &mut rels,
                        &mut out_parts,
                    )
                };
                let mut frame_anchors = String::new();
                if let Some(n) = &new_slicers {
                    frame_anchors.push_str(&n.anchors);
                }
                if let Some(n) = &new_timelines {
                    frame_anchors.push_str(&n.anchors);
                }
                // Changed selections of file slicers: the cache part's item flags.
                for s in ws
                    .slicers
                    .iter()
                    .filter(|s| s.dirty && !s.cache_part.is_empty())
                {
                    if let bo_model::sheet::SlicerSource::Pivot { items, empty, .. } = &s.source {
                        let current = overrides.get(&s.cache_part).cloned().or_else(|| {
                            wb.opaque
                                .parts
                                .iter()
                                .find(|p| p.name == s.cache_part)
                                .map(|p| p.data.clone())
                        });
                        if let Some(xml) = current.and_then(|d| String::from_utf8(d).ok()) {
                            if let Some(patched) =
                                crate::slicer::patch_cache_items(&xml, items, empty)
                            {
                                overrides.insert(s.cache_part.clone(), patched.into_bytes());
                            }
                        }
                    }
                }
                // Changed timeline selections: the cache's `state/selection`.
                for tl in ws
                    .timelines
                    .iter()
                    .filter(|t| t.dirty && !t.cache_part.is_empty())
                {
                    let current = overrides.get(&tl.cache_part).cloned().or_else(|| {
                        wb.opaque
                            .parts
                            .iter()
                            .find(|p| p.name == tl.cache_part)
                            .map(|p| p.data.clone())
                    });
                    if let Some(xml) = current.and_then(|d| String::from_utf8(d).ok()) {
                        if let Some(patched) = crate::timeline::patch_selection(
                            &xml,
                            tl.start.as_deref(),
                            tl.end.as_deref(),
                        ) {
                            overrides.insert(tl.cache_part.clone(), patched.into_bytes());
                        }
                    }
                }
                // Charts (§20.5 drawing → §21.2 chart parts).
                let drawing_rid = write_charts(
                    wb,
                    ws,
                    &path,
                    &mut names,
                    &mut ids,
                    &mut rels,
                    &mut out_parts,
                    &mut overrides,
                    &frame_anchors,
                );
                // Pivot tables (§18.10.1.73).
                write_pivot_tables(
                    wb,
                    ws,
                    &path,
                    &cache_parts,
                    &mut names,
                    &mut ids,
                    &mut rels,
                    &mut out_parts,
                    &mut overrides,
                );
                // [MS-XLSX] x14:conditionalFormattings, first ext of the worksheet extLst.
                let cf_ids = crate::cf_ext::rule_ids(ws);
                let mut unknown = ws.unknown.clone();
                let first = [
                    crate::validation::sheet_ext(ws),
                    crate::cf_ext::sheet_ext(ws, &cf_ids),
                ];
                for ext in first.into_iter().flatten() {
                    unknown = crate::cf_ext::with_first_ext(&unknown, &ext);
                }
                // Sheet exts written from the model: new slicers and timelines, sparkline
                // groups.
                let sheet_ext = crate::sparkline::ext_xml(&ws.sparkline_groups);
                let mut unknown = if sheet_ext.is_empty() {
                    unknown
                } else {
                    crate::slicer::with_ext(&unknown, &sheet_ext)
                };
                if let Some(n) = &new_slicers {
                    slicer_caches.extend(n.caches.iter().cloned());
                    for item in &n.sheet_exts {
                        unknown = crate::slicer::with_ext_item(&unknown, item);
                    }
                }
                if let Some(n) = &new_timelines {
                    timeline_caches.extend(n.caches.iter().cloned());
                    unknown = crate::slicer::with_ext_item(&unknown, &n.sheet_ext);
                }
                // Form controls: patched, removed and new controls.
                let unknown = {
                    let mut ctx = crate::formctl::WriteCtx {
                        sheet_path: &path,
                        opaque: &wb.opaque.parts,
                        overrides: &mut overrides,
                        dropped: &mut dropped,
                        rels: &mut rels,
                        out_parts: &mut out_parts,
                        block: &mut vml_block,
                    };
                    let mut fresh = |p: &str, ext: &str| names.fresh(|n| format!("{p}{n}.{ext}"));
                    let mut alloc = || ids.alloc();
                    let unknown = crate::formctl::write_controls(
                        ws, unknown, &mut ctx, &mut fresh, &mut alloc,
                    );
                    crate::notes::write_boxes(ws, unknown, &mut ctx, &mut fresh, &mut alloc)
                };
                let with_changes;
                let ws_out = if unknown == ws.unknown {
                    ws
                } else {
                    with_changes = Worksheet {
                        unknown,
                        ..ws.clone()
                    };
                    &with_changes
                };
                let xml = sheet_xml(
                    ws_out,
                    &mut sst,
                    &link_ids,
                    &table_rids,
                    drawing_rid.as_deref(),
                );
                if !rels.is_empty() {
                    out_parts.push((
                        bo_opc::rels_part_name(&path),
                        None,
                        bo_opc_rels_xml(&rels).into_bytes(),
                    ));
                }
                wb_rels.push(Relationship {
                    id: rid.clone(),
                    rel_type: REL_WORKSHEET.into(),
                    target: relative_target(&wb_path, &path),
                    mode: TargetMode::Internal,
                });
                out_parts.push((path, Some(CT_WORKSHEET.into()), xml.into_bytes()));
            }
            SheetKind::Opaque { rel_type, part } => {
                moved_references(wb, ws, &mut overrides);
                wb_rels.push(Relationship {
                    id: rid.clone(),
                    rel_type: rel_type.clone(),
                    target: relative_target(&wb_path, part),
                    mode: TargetMode::Internal,
                });
            }
        }
        sheet_rel_ids.push(rid);
    }

    let styles_path = names.fresh(|n| {
        if n == 1 {
            "/xl/styles.xml".into()
        } else {
            format!("/xl/styles{n}.xml")
        }
    });
    // [MS-XLSX] person part (authors of threaded comments).
    if !wb.persons.is_empty() {
        let ppath = "/xl/persons/person.xml".to_owned();
        wb_rels.push(Relationship {
            id: wb_ids.alloc(),
            rel_type: crate::threaded::REL_PERSON.into(),
            target: relative_target(&wb_path, &ppath),
            mode: TargetMode::Internal,
        });
        out_parts.push((
            ppath,
            Some(crate::threaded::CT_PERSON.into()),
            crate::threaded::persons_xml(&wb.persons).into_bytes(),
        ));
    }
    wb_rels.push(Relationship {
        id: wb_ids.alloc(),
        rel_type: REL_STYLES.into(),
        target: relative_target(&wb_path, &styles_path),
        mode: TargetMode::Internal,
    });
    // [MS-XLSX] §2.3.9 checkbox cell controls: complement index on each format and
    // the feature property bag part (kept, patched or created).
    let ctl = crate::cellctl::plan(wb);
    let mut styles = wb.styles.clone();
    for xf in &mut styles.cell_xfs {
        xf.complement = crate::cellctl::complement_of(xf, &ctl);
    }
    if let (Some(part), Some(data)) = (crate::cellctl::fpb_part(wb), ctl.patched) {
        overrides.insert(part, data);
    }
    if let Some(data) = ctl.created {
        let fpb = names.fresh(|n| {
            if n == 1 {
                "/xl/featurePropertyBag/featurePropertyBag.xml".into()
            } else {
                format!("/xl/featurePropertyBag/featurePropertyBag{n}.xml")
            }
        });
        wb_rels.push(Relationship {
            id: wb_ids.alloc(),
            rel_type: crate::cellctl::REL_FPB.into(),
            target: relative_target(&wb_path, &fpb),
            mode: TargetMode::Internal,
        });
        out_parts.push((fpb, Some(crate::cellctl::CT_FPB.into()), data));
    }
    out_parts.push((
        styles_path,
        Some(CT_STYLES.into()),
        write_styles(&styles).into_bytes(),
    ));

    if !sst.items.is_empty() {
        let sst_path = names.fresh(|n| {
            if n == 1 {
                "/xl/sharedStrings.xml".into()
            } else {
                format!("/xl/sharedStrings{n}.xml")
            }
        });
        wb_rels.push(Relationship {
            id: wb_ids.alloc(),
            rel_type: REL_SHARED_STRINGS.into(),
            target: relative_target(&wb_path, &sst_path),
            mode: TargetMode::Internal,
        });
        out_parts.push((
            sst_path,
            Some(CT_SHARED_STRINGS.into()),
            sst.to_xml().into_bytes(),
        ));
    }

    // Slicer caches of new slicers: workbook relationships and the extension listing them.
    let mut wb_unknown = wb.unknown.clone();
    for (part, table) in &slicer_caches {
        let id = wb_ids.alloc();
        wb_rels.push(Relationship {
            id: id.clone(),
            rel_type: crate::slicer::REL_SLICER_CACHE.into(),
            target: relative_target(&wb_path, part),
            mode: TargetMode::Internal,
        });
        wb_unknown =
            crate::slicer::with_ext_item(&wb_unknown, &crate::slicer::workbook_ext(&id, *table));
    }
    // Timeline caches of new timelines, likewise.
    for part in &timeline_caches {
        let id = wb_ids.alloc();
        wb_rels.push(Relationship {
            id: id.clone(),
            rel_type: crate::timeline::REL_TIMELINE_CACHE.into(),
            target: relative_target(&wb_path, part),
            mode: TargetMode::Internal,
        });
        wb_unknown = crate::slicer::with_ext_item(&wb_unknown, &crate::timeline::workbook_ext(&id));
    }
    out_parts.push((
        bo_opc::rels_part_name(&wb_path),
        None,
        bo_opc_rels_xml(&wb_rels).into_bytes(),
    ));
    let wb_ct = wb
        .opaque
        .workbook_content_type
        .clone()
        .unwrap_or_else(|| CT_WORKBOOK.into());
    out_parts.push((
        wb_path.clone(),
        Some(wb_ct),
        workbook_xml(wb, &wb_unknown, &sheet_ids, &sheet_rel_ids, &cache_rids).into_bytes(),
    ));
    out_parts.push((
        "/_rels/.rels".into(),
        None,
        bo_opc_rels_xml(&pkg_rels).into_bytes(),
    ));

    // Content types (ECMA-376 Part 2, §10.1.2).
    let mut ct = ContentTypes {
        defaults: wb.opaque.content_type_defaults.clone(),
        overrides: Vec::new(),
    };
    for (ext, t) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        if !ct.defaults.iter().any(|(e, _)| e.eq_ignore_ascii_case(ext)) {
            ct.defaults.push((ext.into(), t.into()));
        }
    }
    for p in wb
        .opaque
        .parts
        .iter()
        .filter(|p| !dropped.contains(&p.name))
    {
        if let Some(t) = &p.content_type {
            ct.overrides.push((p.name.clone(), t.clone()));
        }
    }
    for (name, t, _) in &out_parts {
        if let Some(t) = t {
            ct.overrides.push((name.clone(), t.clone()));
        }
    }

    let mut pkg = Package::new();
    pkg.set_content_types(&ct);
    for (name, _, data) in out_parts {
        pkg.put_part(&name, data);
    }
    for p in wb
        .opaque
        .parts
        .iter()
        .filter(|p| !dropped.contains(&p.name))
    {
        let data = overrides.remove(&p.name).unwrap_or_else(|| p.data.clone());
        let data = crate::hfpicture::repaired(&p.name, &data).unwrap_or(data);
        pkg.put_part(&p.name, data);
    }
    crate::repair::sliced_pivots(&mut pkg);
    crate::unused::leave_out(wb, &mut pkg, &wb_path)?;
    bo_opc::chart_style::complete(&mut pkg)?;
    Ok(pkg.write()?)
}

/// Charts that are not edited but whose series references moved (rows/columns inserted or
/// deleted): only the `c:f` texts change, the rest of the part is kept.
fn moved_references(wb: &Workbook, ws: &Worksheet, overrides: &mut HashMap<String, Vec<u8>>) {
    for c in ws.charts.iter().filter(|c| !c.dirty && !c.part.is_empty()) {
        let part = wb.opaque.parts.iter().find(|p| p.name == c.part);
        if let Some(xml) = part.and_then(|p| crate::chart::patch_refs(&p.data, &c.part, c)) {
            overrides.insert(c.part.clone(), xml);
        }
    }
}

/// Writes new and edited charts of `ws`; returns the relationship id of a
/// drawing created for the sheet (to reference from `<drawing r:id>`).
#[allow(clippy::too_many_arguments)]
fn write_charts(
    wb: &Workbook,
    ws: &Worksheet,
    sheet_path: &str,
    names: &mut Names,
    ids: &mut RelIds,
    rels: &mut Vec<Relationship>,
    out_parts: &mut Vec<(String, Option<String>, Vec<u8>)>,
    overrides: &mut HashMap<String, Vec<u8>>,
    extra_anchors: &str,
) -> Option<String> {
    use crate::chart_write::{
        add_relationships, anchor_xml, append_to_drawing, chart_space_xml, drawing_xml, CT_CHART,
        CT_DRAWING, REL_DRAWING,
    };
    let opaque = |name: &str| wb.opaque.parts.iter().find(|p| p.name == name);
    // Edited charts: regenerate the part in place.
    let space = |c: &bo_model::sheet::Chart| {
        if c.plots.first().is_some_and(|p| p.kind.is_ex()) {
            crate::chartex::chartex_space_xml(c)
        } else {
            chart_space_xml(c)
        }
    };
    for c in ws.charts.iter().filter(|c| c.dirty && !c.part.is_empty()) {
        if opaque(&c.part).is_some() {
            overrides.insert(c.part.clone(), space(c).into_bytes());
        }
    }
    // Anchors of file charts moved by inserted / deleted rows and columns.
    if let Some(si) = wb.sheets.iter().position(|s| std::ptr::eq(s, ws)) {
        crate::chart_write::sync_anchors(wb, si, overrides);
    }
    // Those of the file's groups, shapes and pictures.
    for r in (ws.rels.iter()).filter(|r| !r.external && r.rel_type.ends_with("/drawing")) {
        let data = (overrides.get(&r.target).map(Vec::as_slice))
            .or_else(|| opaque(&r.target).map(|p| p.data.as_slice()));
        if let Some(d) = data.and_then(|d| crate::group::synced(d, &r.target, ws)) {
            overrides.insert(r.target.clone(), d);
        }
    }
    moved_references(wb, ws, overrides);
    // Those with an anchor of their own first, then those in new groups.
    let to_place = |grouped: bool| {
        (ws.charts.iter())
            .filter(move |c| (c.part.is_empty() || c.unplaced) && c.in_group.is_some() == grouped)
    };
    let new: Vec<&bo_model::sheet::Chart> = to_place(false).chain(to_place(true)).collect();
    let free = to_place(false).count();
    // New SmartArt frames (CORE-SMART-005); edited file diagrams are rewritten in place.
    crate::diagram_write::write_edited(wb, ws, overrides, out_parts);
    let new_diagrams = crate::diagram_write::new_diagrams(ws);
    // New groups of shapes (CORE-SMART-004: a diagram converted to shapes).
    let new_groups = crate::group::new_groups(ws);
    if new.is_empty()
        && extra_anchors.is_empty()
        && new_diagrams.is_empty()
        && new_groups.is_empty()
    {
        for r in ws
            .rels
            .iter()
            .filter(|r| !r.external && r.rel_type.ends_with("/drawing"))
        {
            let rels_name = bo_opc::rels_part_name(&r.target);
            let part = |name: &str| {
                overrides
                    .get(name)
                    .cloned()
                    .or_else(|| opaque(name).map(|p| p.data.clone()))
            };
            let Some(data) = part(&r.target) else {
                continue;
            };
            let rels = part(&rels_name).unwrap_or_default();
            if let Some(d) = draw_sorted(&data, ws, &r.target, &rels, &[]) {
                overrides.insert(r.target.clone(), d);
            }
        }
        return None;
    }
    let is_ex = |c: &bo_model::sheet::Chart| c.plots.first().is_some_and(|p| p.kind.is_ex());
    let in_package = |c: &bo_model::sheet::Chart| c.unplaced && opaque(&c.part).is_some();
    let paths: Vec<String> = new
        .iter()
        .map(|c| {
            if in_package(c) {
                c.part.clone()
            } else if is_ex(c) {
                names.fresh(|n| format!("/xl/charts/chartEx{n}.xml"))
            } else {
                names.fresh(|n| format!("/xl/charts/chart{n}.xml"))
            }
        })
        .collect();
    for (c, p) in new.iter().zip(&paths).filter(|(c, _)| !in_package(c)) {
        let ct = if is_ex(c) {
            crate::chartex::CT_CHARTEX
        } else {
            CT_CHART
        };
        out_parts.push((p.clone(), Some(ct.into()), space(c).into_bytes()));
    }
    let existing = ws
        .rels
        .iter()
        .find(|r| !r.external && r.rel_type.ends_with("/drawing"))
        .map(|r| r.target.clone())
        .filter(|d| opaque(d).is_some());
    let (dpath, created) = match existing {
        Some(d) => (d, false),
        None => (
            names.fresh(|n| format!("/xl/drawings/drawing{n}.xml")),
            true,
        ),
    };
    let rels_name = bo_opc::rels_part_name(&dpath);
    let targets: Vec<(String, bool)> = paths
        .iter()
        .zip(&new)
        .map(|(p, c)| (relative_target(&dpath, p), is_ex(c)))
        .collect();
    let old_rels = overrides
        .get(&rels_name)
        .cloned()
        .or_else(|| opaque(&rels_name).map(|p| p.data.clone()));
    let (rels_bytes, chart_ids) = add_relationships(old_rels.as_deref(), &targets);
    // Shape ids unique within the drawing (§20.5.2.8 cNvPr/@id).
    let base_id: u32 = if created {
        2
    } else {
        1000 + 10 * ws.charts.len() as u32
    };
    let mut anchors: String = new[..free]
        .iter()
        .zip(&chart_ids)
        .enumerate()
        .map(|(i, (c, id))| anchor_xml(c, base_id + i as u32, id))
        .collect();
    anchors.push_str(extra_anchors);
    let (rels_bytes, diagram_anchors) = crate::diagram_write::append_new(
        rels_bytes,
        &dpath,
        &new_diagrams,
        base_id + new.len() as u32 + 100,
        out_parts,
    );
    anchors.push_str(&diagram_anchors);
    let (rels_bytes, group_anchors) = crate::group::append_new(
        rels_bytes,
        &dpath,
        &new_groups,
        &|key, id| {
            let of = |c: &&bo_model::sheet::Chart| {
                (c.in_group.as_ref()).is_some_and(|g| g.key == key && g.id == id)
            };
            chart_ids.get(new.iter().position(of)?).cloned()
        },
        base_id + new.len() as u32 + 100 + 10 * new_diagrams.len() as u32,
        &|name| opaque(name).is_some(),
        out_parts,
    );
    anchors.push_str(&group_anchors);
    // The order the objects are drawn in (§20.5.2.35 wsDr).
    let places = crate::draw_order::new_places(ws, crate::draw_order::count(extra_anchors));
    let drels = rels_bytes.clone();
    if opaque(&rels_name).is_some() {
        overrides.insert(rels_name, rels_bytes);
    } else {
        out_parts.push((rels_name, None, rels_bytes));
    }
    if created {
        let data = drawing_xml(&anchors).into_bytes();
        let sorted = draw_sorted(&data, ws, &dpath, &drels, &places);
        out_parts.push((
            dpath.clone(),
            Some(CT_DRAWING.into()),
            sorted.unwrap_or(data),
        ));
        let id = ids.alloc();
        rels.push(Relationship {
            id: id.clone(),
            rel_type: REL_DRAWING.into(),
            target: relative_target(sheet_path, &dpath),
            mode: TargetMode::Internal,
        });
        Some(id)
    } else {
        let base = overrides
            .get(&dpath)
            .cloned()
            .or_else(|| opaque(&dpath).map(|p| p.data.clone()))
            .unwrap_or_default();
        if let Some(d) = append_to_drawing(&base, &anchors) {
            let sorted = draw_sorted(&d, ws, &dpath, &drels, &places);
            overrides.insert(dpath, sorted.unwrap_or(d));
        }
        None
    }
}

/// The drawing part `dpath` with its anchors in the draw order of `ws`; `None` when they are.
fn draw_sorted(
    data: &[u8],
    ws: &Worksheet,
    dpath: &str,
    rels: &[u8],
    new: &[Option<i64>],
) -> Option<Vec<u8>> {
    let targets = std::str::from_utf8(rels)
        .map(crate::chart_write::relationship_targets)
        .unwrap_or_default();
    let chart_part = |id: &str| {
        targets
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, t)| bo_opc::resolve_target(dpath, t))
    };
    crate::draw_order::sort_anchors(data, ws, &chart_part, new)
}

/// Writes the parts of new and refreshed pivot caches; returns the workbook
/// relationship id of every cache (in [`Workbook::pivot_caches`] order) and the
/// definition part of each cache id.
#[allow(clippy::too_many_arguments)]
fn write_pivot_caches(
    wb: &Workbook,
    wb_path: &str,
    names: &mut Names,
    wb_ids: &mut RelIds,
    wb_rels: &mut Vec<Relationship>,
    out_parts: &mut Vec<(String, Option<String>, Vec<u8>)>,
    overrides: &mut HashMap<String, Vec<u8>>,
) -> (Vec<String>, HashMap<u32, String>) {
    use crate::pivot_write::{
        cache_definition_xml, cache_records_xml, single_rels_xml, CT_PIVOT_CACHE_DEFINITION,
        CT_PIVOT_CACHE_RECORDS, REL_PIVOT_CACHE_DEFINITION, REL_PIVOT_CACHE_RECORDS,
    };
    let opaque = |name: &str| wb.opaque.parts.iter().any(|p| p.name == name);
    let mut put = |name: String, ct: &str, data: Vec<u8>, out_parts: &mut Vec<_>| {
        if opaque(&name) {
            overrides.insert(name, data);
        } else {
            out_parts.push((name, (!ct.is_empty()).then(|| ct.to_owned()), data));
        }
    };
    let mut rids = Vec::with_capacity(wb.pivot_caches.len());
    let mut parts = HashMap::new();
    // Caches kept as read that may lack their [MS-XLSX] `x14:pivotCacheDefinition` extension.
    let mut ext_patches: Vec<&bo_model::sheet::PivotCache> = Vec::new();
    for c in &wb.pivot_caches {
        let new = c.part.is_empty() && c.rel_id.is_empty();
        if new || (c.dirty && !c.part.is_empty()) {
            let def = if new {
                names.fresh(|n| format!("/xl/pivotCache/pivotCacheDefinition{n}.xml"))
            } else {
                c.part.clone()
            };
            let rec = c.records_part.clone().filter(|_| !new).unwrap_or_else(|| {
                names.fresh(|n| format!("/xl/pivotCache/pivotCacheRecords{n}.xml"))
            });
            put(
                def.clone(),
                CT_PIVOT_CACHE_DEFINITION,
                cache_definition_xml(c, "rId1", &wb.styles, wb.date1904).into_bytes(),
                out_parts,
            );
            put(
                rec.clone(),
                CT_PIVOT_CACHE_RECORDS,
                cache_records_xml(c).into_bytes(),
                out_parts,
            );
            put(
                bo_opc::rels_part_name(&def),
                "",
                single_rels_xml(REL_PIVOT_CACHE_RECORDS, &relative_target(&def, &rec)).into_bytes(),
                out_parts,
            );
            if new {
                let id = wb_ids.alloc();
                wb_rels.push(Relationship {
                    id: id.clone(),
                    rel_type: REL_PIVOT_CACHE_DEFINITION.into(),
                    target: relative_target(wb_path, &def),
                    mode: TargetMode::Internal,
                });
                rids.push(id);
            } else {
                rids.push(c.rel_id.clone());
            }
            parts.insert(c.cache_id, def);
        } else {
            rids.push(c.rel_id.clone());
            if !c.part.is_empty() {
                parts.insert(c.cache_id, c.part.clone());
                // Source moved by inserted / deleted rows or columns: only the
                // worksheetSource ref changes (§18.10.1.98), the part is kept.
                let patched = c.source_ref.as_deref().and_then(|r| {
                    wb.opaque
                        .parts
                        .iter()
                        .find(|p| p.name == c.part)
                        .and_then(|p| patch_attr(&p.data, "worksheetSource", "ref", r))
                });
                if let Some(x) = patched {
                    put(c.part.clone(), "", x, out_parts);
                }
                ext_patches.push(c);
            }
        }
    }
    // A slicer or timeline added to a cache kept as read: the extension naming the cache.
    for c in ext_patches {
        let current = overrides.get(&c.part).cloned().or_else(|| {
            wb.opaque
                .parts
                .iter()
                .find(|p| p.name == c.part)
                .map(|p| p.data.clone())
        });
        if let Some(x) = current
            .and_then(|d| String::from_utf8(d).ok())
            .and_then(|t| crate::pivot_write::patch_cache_ext(&t, c))
        {
            overrides.insert(c.part.clone(), x.into_bytes());
        }
    }
    (rids, parts)
}

/// `data` with attribute `attr` of the first `element` start tag (any
/// prefix) set to `value`; `None` when it already has that value or is absent.
fn patch_attr(data: &[u8], element: &str, attr: &str, value: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(data).ok()?;
    let pos = text
        .find(&format!("<{element} "))
        .or_else(|| text.find(&format!(":{element} ")))?;
    let end = text[pos..].find('>')? + pos;
    let key = format!(" {attr}=\"");
    let a = text[pos..end].find(&key)? + pos + key.len();
    let b = text[a..end].find('"')? + a;
    let v = bo_opc::xml::escape(value);
    (text[a..b] != v).then(|| format!("{}{v}{}", &text[..a], &text[b..]).into_bytes())
}

/// Writes new and edited pivot tables of `ws`.
#[allow(clippy::too_many_arguments)]
fn write_pivot_tables(
    wb: &Workbook,
    ws: &Worksheet,
    sheet_path: &str,
    cache_parts: &HashMap<u32, String>,
    names: &mut Names,
    ids: &mut RelIds,
    rels: &mut Vec<Relationship>,
    out_parts: &mut Vec<(String, Option<String>, Vec<u8>)>,
    overrides: &mut HashMap<String, Vec<u8>>,
) {
    use crate::pivot_write::{
        pivot_table_xml, single_rels_xml, CT_PIVOT_TABLE, REL_PIVOT_CACHE_DEFINITION,
        REL_PIVOT_TABLE,
    };
    for pt in &ws.pivots {
        let Some(cache) = wb.pivot_caches.iter().find(|c| c.cache_id == pt.cache_id) else {
            continue;
        };
        if pt.part.is_empty() {
            let Some(def) = cache_parts.get(&pt.cache_id) else {
                continue;
            };
            let path = names.fresh(|n| format!("/xl/pivotTables/pivotTable{n}.xml"));
            rels.push(Relationship {
                id: ids.alloc(),
                rel_type: REL_PIVOT_TABLE.into(),
                target: relative_target(sheet_path, &path),
                mode: TargetMode::Internal,
            });
            out_parts.push((
                bo_opc::rels_part_name(&path),
                None,
                single_rels_xml(REL_PIVOT_CACHE_DEFINITION, &relative_target(&path, def))
                    .into_bytes(),
            ));
            out_parts.push((
                path,
                Some(CT_PIVOT_TABLE.into()),
                pivot_table_xml(pt, cache).into_bytes(),
            ));
        } else if pt.dirty && wb.opaque.parts.iter().any(|p| p.name == pt.part) {
            overrides.insert(pt.part.clone(), pivot_table_xml(pt, cache).into_bytes());
        } else if let Some(p) = wb.opaque.parts.iter().find(|p| p.name == pt.part) {
            // Report moved by inserted / deleted rows or columns (§18.10.1.49 location ref), or
            // a header line our own older files gave wrongly (see `read_pivot_table`); the rest
            // of the part is kept.
            let (place, header) = (pt.location.to_string(), pt.first_header_row.to_string());
            let mut data: Option<Vec<u8>> = None;
            for (attr, value) in [("ref", &place), ("firstHeaderRow", &header)] {
                let now = data.as_deref().unwrap_or(&p.data);
                if let Some(x) = patch_attr(now, "location", attr, value) {
                    data = Some(x);
                }
            }
            if let Some(x) = data {
                overrides.insert(pt.part.clone(), x);
            }
        }
    }
}

pub(crate) fn bo_opc_rels_xml(rels: &[Relationship]) -> String {
    // Same serialization as bo-opc's relationships writer.
    let mut p = Package::new();
    p.set_relationships("/", rels);
    p.part("/_rels/.rels")
        .map(|x| String::from_utf8_lossy(&x.data).into_owned())
        .unwrap_or_default()
}

/// §18.2.27 workbook.
fn workbook_xml(
    wb: &Workbook,
    unknown: &[bo_model::sheet::RawXml],
    sheet_ids: &[u32],
    rel_ids: &[String],
    cache_rids: &[String],
) -> String {
    let mut out = String::from(XML_DECL);
    out.push_str("<workbook");
    root_attrs(&mut out, &wb.root_attrs, true);
    out.push('>');
    emit_ordered(&mut out, WORKBOOK_SCHEMA, unknown, |slot, out| match slot {
        // §18.2.28 workbookPr
        "workbookPr" if wb.date1904 || !wb.workbook_pr_attrs.is_empty() => {
            out.push_str("<workbookPr");
            a_true(out, "date1904", wb.date1904);
            a_raw(out, &wb.workbook_pr_attrs);
            out.push_str("/>");
        }
        // §18.2.20 sheets
        "sheets" => {
            out.push_str("<sheets>");
            for (i, ws) in wb.sheets.iter().enumerate() {
                out.push_str("<sheet");
                a(out, "name", &ws.name);
                a(out, "sheetId", &sheet_ids[i].to_string());
                match ws.state {
                    SheetState::Visible => {}
                    SheetState::Hidden => a(out, "state", "hidden"),
                    SheetState::VeryHidden => a(out, "state", "veryHidden"),
                }
                a(out, "r:id", &rel_ids[i]);
                out.push_str("/>");
            }
            out.push_str("</sheets>");
        }
        // §18.2.6 definedNames
        "definedNames" => {
            let mut items = String::new();
            let mut dn =
                |name: &str, local: Option<u32>, hidden: bool, attrs: &[RawAttr], f: &str| {
                    items.push_str("<definedName");
                    a(&mut items, "name", name);
                    a_opt(&mut items, "localSheetId", local.as_ref());
                    a_true(&mut items, "hidden", hidden);
                    a_raw(&mut items, attrs);
                    // [MS-XLSX] 2.2.2 storage prefixes.
                    let _ = write!(
                        items,
                        ">{}</definedName>",
                        escape(&bo_formula::to_storage(f))
                    );
                };
            // One name of a filter for each sheet; that of an advanced filter gives way.
            let filtered = |d: &DefinedName| {
                let sheet = d.local_sheet.and_then(|i| wb.sheets.get(i as usize));
                d.name == crate::autofilter::FILTER_DATABASE
                    && sheet.is_some_and(|s| s.auto_filter.is_some())
            };
            for d in wb.defined_names.iter().filter(|d| !filtered(d)) {
                dn(&d.name, d.local_sheet, d.hidden, &d.attrs, &d.formula);
            }
            for (i, ws) in wb.sheets.iter().enumerate() {
                if let Some(f) = crate::autofilter::filter_database(ws) {
                    let name = crate::autofilter::FILTER_DATABASE;
                    dn(name, Some(i as u32), true, &[], &f);
                }
                if let Some(f) = &ws.print_area {
                    dn("_xlnm.Print_Area", Some(i as u32), false, &[], f);
                }
                if let Some(f) = &ws.print_titles {
                    dn("_xlnm.Print_Titles", Some(i as u32), false, &[], f);
                }
                // Hidden rows / columns / print area of the custom views (hidden names).
                for (name, f) in crate::custom_views::view_names(ws) {
                    dn(&name, Some(i as u32), true, &[], &f);
                }
            }
            if !items.is_empty() {
                let _ = write!(out, "<definedNames>{items}</definedNames>");
            }
        }
        // §18.2.3 customWorkbookViews
        "customWorkbookViews" => {
            crate::custom_views::write_custom_workbook_views(out, &wb.custom_views);
        }
        // §18.2.22 pivotCaches
        "pivotCaches" if !wb.pivot_caches.is_empty() => {
            out.push_str("<pivotCaches>");
            for (c, rid) in wb.pivot_caches.iter().zip(cache_rids) {
                out.push_str("<pivotCache");
                a(out, "cacheId", &c.cache_id.to_string());
                a(out, "r:id", rid);
                out.push_str("/>");
            }
            out.push_str("</pivotCaches>");
        }
        _ => {}
    });
    out.push_str("</workbook>");
    out
}

/// Shared string table builder (§18.4.9).
#[derive(Default)]
struct SharedStrings {
    items: Vec<String>,
    index: HashMap<String, usize>,
    count: usize,
}

impl SharedStrings {
    fn add(&mut self, v: &CellValue) -> usize {
        let mut si = String::from("<si>");
        match v {
            CellValue::RichText(runs) => write_runs(&mut si, runs),
            other => write_t(&mut si, &other.as_text().unwrap_or_default()),
        }
        si.push_str("</si>");
        self.count += 1;
        if let Some(i) = self.index.get(&si) {
            return *i;
        }
        self.items.push(si.clone());
        self.index.insert(si, self.items.len() - 1);
        self.items.len() - 1
    }

    fn to_xml(&self) -> String {
        let mut out = String::from(XML_DECL);
        let _ = write!(
            out,
            "<sst xmlns=\"{SML_NS}\" count=\"{}\" uniqueCount=\"{}\">",
            self.count,
            self.items.len()
        );
        for i in &self.items {
            out.push_str(i);
        }
        out.push_str("</sst>");
        out
    }
}

/// `t` element (§18.4.12) with `ST_Xstring` escaping.
fn write_t(out: &mut String, text: &str) {
    if needs_preserve(text) {
        out.push_str("<t xml:space=\"preserve\">");
    } else {
        out.push_str("<t>");
    }
    out.push_str(&xstring_encode(text));
    out.push_str("</t>");
}

/// Rich text runs (§18.4.4 r).
fn write_runs(out: &mut String, runs: &[TextRun]) {
    for r in runs {
        out.push_str("<r>");
        if let Some(f) = &r.font {
            write_font(out, f, true);
        }
        write_t(out, &r.text);
        out.push_str("</r>");
    }
}

/// §18.3.1.99 worksheet.
fn sheet_xml(
    ws: &Worksheet,
    sst: &mut SharedStrings,
    link_ids: &[Option<String>],
    table_rids: &[String],
    drawing_rid: Option<&str>,
) -> String {
    let mut out = String::from(XML_DECL);
    out.push_str("<worksheet");
    root_attrs(&mut out, &ws.root_attrs, true);
    out.push('>');
    emit_ordered(
        &mut out,
        SHEET_SCHEMA,
        &ws.unknown,
        |slot, out| match slot {
            "sheetPr" => write_sheet_pr(out, ws),
            // §18.3.1.35 dimension
            "dimension" => {
                let dim = ws
                    .used_range()
                    .unwrap_or_else(|| CellRange::single(CellRef::new(0, 0)));
                let _ = write!(out, "<dimension ref=\"{dim}\"/>");
            }
            // A sheet without a view opens in the reference with its set row heights shrunk by
            // the scale of the screen (15 pt become 12 at 125 %, measured), so one is always there.
            "sheetViews" if ws.views.is_empty() => {
                out.push_str("<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>");
            }
            "sheetViews" => write_views(out, ws),
            "sheetFormatPr" => write_format(out, ws),
            // §18.3.1.26 customSheetViews
            "customSheetViews" => {
                crate::custom_views::write_custom_sheet_views(out, &ws.custom_views);
            }
            "cols" if !ws.cols.is_empty() => {
                out.push_str("<cols>");
                for c in &ws.cols {
                    out.push_str("<col");
                    a(out, "min", &(c.min + 1).to_string());
                    a(out, "max", &(c.max + 1).to_string());
                    a_optf(out, "width", c.width);
                    a_opt(out, "style", c.style.as_ref());
                    a_true(out, "hidden", c.hidden);
                    a_true(out, "bestFit", c.best_fit);
                    a_true(out, "customWidth", c.custom_width);
                    if c.outline_level > 0 {
                        a(out, "outlineLevel", &c.outline_level.to_string());
                    }
                    a_true(out, "collapsed", c.collapsed);
                    out.push_str("/>");
                }
                out.push_str("</cols>");
            }
            "sheetData" => write_sheet_data(out, ws, sst),
            // §18.3.1 scenarios (CT_Scenarios)
            "scenarios" => {
                if let Some(sc) = &ws.scenarios {
                    crate::scenario::write_scenarios(out, sc);
                }
            }
            "autoFilter" => {
                if let Some(af) = &ws.auto_filter {
                    crate::autofilter::write_auto_filter(out, af);
                }
            }
            "mergeCells" if !ws.merges.is_empty() => {
                let _ = write!(out, "<mergeCells count=\"{}\">", ws.merges.len());
                for m in &ws.merges {
                    let _ = write!(out, "<mergeCell ref=\"{m}\"/>");
                }
                out.push_str("</mergeCells>");
            }
            "conditionalFormatting" => {
                let ids = crate::cf_ext::rule_ids(ws);
                for (bi, cf) in ws.conditional_formats.iter().enumerate() {
                    // Rules kept only in the x14 extension are written by `cf_ext`.
                    let rules: Vec<(usize, &CfRule)> = cf
                        .rules
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| !crate::cf_ext::ext_only(cf, r))
                        .collect();
                    if rules.is_empty() {
                        continue;
                    }
                    out.push_str("<conditionalFormatting");
                    a_true(out, "pivot", crate::cf_ext::of_a_pivot(ws, cf));
                    a(out, "sqref", &sqref_to_string(&cf.sqref));
                    out.push('>');
                    for (ri, r) in rules {
                        write_cf_rule(out, r, ids.get(&(bi, ri)).map(String::as_str));
                    }
                    out.push_str("</conditionalFormatting>");
                }
            }
            "dataValidations" => crate::validation::write(out, ws),
            "hyperlinks" if !ws.hyperlinks.is_empty() => {
                out.push_str("<hyperlinks>");
                for (h, id) in ws.hyperlinks.iter().zip(link_ids) {
                    out.push_str("<hyperlink");
                    a(out, "ref", &h.range.to_string());
                    a_opt(out, "r:id", id.as_ref());
                    a_opt(out, "location", h.location.as_ref());
                    a_opt(out, "tooltip", h.tooltip.as_ref());
                    a_opt(out, "display", h.display.as_ref());
                    out.push_str("/>");
                }
                out.push_str("</hyperlinks>");
            }
            // §18.3.1.70 printOptions, §18.3.1.62 pageMargins, §18.3.1.63 pageSetup,
            // §18.3.1.46 headerFooter, §18.3.1.74 rowBreaks, §18.3.1.14 colBreaks
            "printOptions" | "pageMargins" | "pageSetup" | "headerFooter" | "rowBreaks"
            | "colBreaks" => write_page_part(out, slot, &ws.page_setup),
            // §18.3.1.36 drawing (only when the writer created the drawing part).
            "drawing" if drawing_rid.is_some() => {
                let _ = write!(
                    out,
                    "<drawing r:id=\"{}\"/>",
                    escape(drawing_rid.unwrap_or_default())
                );
            }
            "tableParts" if !table_rids.is_empty() => {
                let _ = write!(out, "<tableParts count=\"{}\">", table_rids.len());
                for id in table_rids {
                    let _ = write!(out, "<tablePart r:id=\"{}\"/>", escape(id));
                }
                out.push_str("</tableParts>");
            }
            _ => {}
        },
    );
    out.push_str("</worksheet>");
    out
}

/// Print settings shared by `worksheet` and `customSheetView` (§18.3.1.25):
/// `printOptions`, `pageMargins`, `pageSetup`, `headerFooter`, `rowBreaks`, `colBreaks`.
pub(crate) fn write_page_part(out: &mut String, slot: &str, p: &bo_model::sheet::PageSetup) {
    match slot {
        "printOptions" => {
            if p.has_print_options
                || p.print_grid_lines
                || p.print_headings
                || p.horizontal_centered
                || p.vertical_centered
            {
                out.push_str("<printOptions");
                a_true(out, "horizontalCentered", p.horizontal_centered);
                a_true(out, "verticalCentered", p.vertical_centered);
                a_true(out, "headings", p.print_headings);
                a_true(out, "gridLines", p.print_grid_lines);
                out.push_str("/>");
            }
        }
        "pageMargins" => {
            if let Some(m) = &p.margins {
                out.push_str("<pageMargins");
                a(out, "left", &fmt_f64(m.left));
                a(out, "right", &fmt_f64(m.right));
                a(out, "top", &fmt_f64(m.top));
                a(out, "bottom", &fmt_f64(m.bottom));
                a(out, "header", &fmt_f64(m.header));
                a(out, "footer", &fmt_f64(m.footer));
                out.push_str("/>");
            }
        }
        "pageSetup" => {
            if p.has_page_setup
                || p.paper_size.is_some()
                || p.orientation.is_some()
                || p.scale.is_some()
                || p.fit_to_width.is_some()
                || p.fit_to_height.is_some()
                || !p.attrs.is_empty()
            {
                out.push_str("<pageSetup");
                a_opt(out, "paperSize", p.paper_size.as_ref());
                a_opt(out, "scale", p.scale.as_ref());
                a_opt(out, "fitToWidth", p.fit_to_width.as_ref());
                a_opt(out, "fitToHeight", p.fit_to_height.as_ref());
                a_opt(out, "orientation", p.orientation.as_ref());
                a_raw(out, &p.attrs);
                out.push_str("/>");
            }
        }
        // §18.3.1.46 headerFooter (children in CT_HeaderFooter sequence order).
        "headerFooter" => {
            let texts = [
                ("oddHeader", &p.odd_header),
                ("oddFooter", &p.odd_footer),
                ("evenHeader", &p.even_header),
                ("evenFooter", &p.even_footer),
                ("firstHeader", &p.first_header),
                ("firstFooter", &p.first_footer),
            ];
            if let Some(raw) = &p.header_footer_raw {
                out.push_str(raw);
            } else if texts.iter().any(|(_, t)| t.is_some())
                || p.different_odd_even
                || p.different_first
                || !p.header_footer_attrs.is_empty()
            {
                out.push_str("<headerFooter");
                a_true(out, "differentOddEven", p.different_odd_even);
                a_true(out, "differentFirst", p.different_first);
                a_raw(out, &p.header_footer_attrs);
                out.push('>');
                for (name, t) in texts {
                    if let Some(t) = t {
                        let _ = write!(out, "<{name}>{}</{name}>", escape(t));
                    }
                }
                out.push_str("</headerFooter>");
            }
        }
        "rowBreaks" => write_breaks(out, "rowBreaks", &p.row_breaks, 16_383),
        "colBreaks" => write_breaks(out, "colBreaks", &p.col_breaks, 1_048_575),
        _ => {}
    }
}

/// §18.3.1.74 rowBreaks / §18.3.1.14 colBreaks.
fn write_breaks(out: &mut String, tag: &str, breaks: &[u32], max: u32) {
    if breaks.is_empty() {
        return;
    }
    let _ = write!(
        out,
        "<{tag} count=\"{n}\" manualBreakCount=\"{n}\">",
        n = breaks.len()
    );
    for b in breaks {
        let _ = write!(out, "<brk id=\"{}\" max=\"{max}\" man=\"1\"/>", b + 1);
    }
    let _ = write!(out, "</{tag}>");
}

/// §18.3.1.82 sheetPr.
fn write_sheet_pr(out: &mut String, ws: &Worksheet) {
    let p = &ws.props;
    let outline =
        p.summary_below.is_some() || p.summary_right.is_some() || !p.outline_attrs.is_empty();
    let setup = p.fit_to_page.is_some() || !p.page_setup_attrs.is_empty();
    if !p.present && p.tab_color.is_none() && !outline && !setup && p.attrs.is_empty() {
        return;
    }
    out.push_str("<sheetPr");
    a_raw(out, &p.attrs);
    if p.tab_color.is_none() && !outline && !setup {
        out.push_str("/>");
        return;
    }
    out.push('>');
    if let Some(c) = &p.tab_color {
        write_color(out, "tabColor", c);
    }
    if outline {
        out.push_str("<outlinePr");
        a_optb(out, "summaryBelow", p.summary_below);
        a_optb(out, "summaryRight", p.summary_right);
        a_raw(out, &p.outline_attrs);
        out.push_str("/>");
    }
    if setup {
        out.push_str("<pageSetUpPr");
        a_optb(out, "fitToPage", p.fit_to_page);
        a_raw(out, &p.page_setup_attrs);
        out.push_str("/>");
    }
    out.push_str("</sheetPr>");
}

/// §18.3.1.88 sheetViews.
fn write_views(out: &mut String, ws: &Worksheet) {
    out.push_str("<sheetViews>");
    for v in &ws.views {
        out.push_str("<sheetView");
        a_true(out, "tabSelected", v.tab_selected);
        a_optb(out, "showGridLines", v.show_grid_lines);
        a_optb(out, "showRowColHeaders", v.show_headers);
        a_true(out, "rightToLeft", v.right_to_left);
        a_opt(out, "topLeftCell", v.top_left_cell.as_ref());
        a_opt(out, "zoomScale", v.zoom_scale.as_ref());
        a_raw(out, &v.attrs);
        a(out, "workbookViewId", &v.workbook_view_id.to_string());
        out.push('>');
        emit_unknown(out, &v.unknown, "");
        if let Some(p) = &v.pane {
            write_pane(out, p);
        }
        emit_unknown(out, &v.unknown, "pane");
        for s in &v.selections {
            out.push_str("<selection");
            a_raw(out, s);
            out.push_str("/>");
        }
        emit_unknown(out, &v.unknown, "selection");
        emit_unknown(out, &v.unknown, "pivotSelection");
        emit_unknown(out, &v.unknown, "extLst");
        out.push_str("</sheetView>");
    }
    out.push_str("</sheetViews>");
}

/// §18.3.1.66 pane.
pub(crate) fn write_pane(out: &mut String, p: &bo_model::sheet::Pane) {
    out.push_str("<pane");
    if p.x_split != 0.0 {
        a(out, "xSplit", &fmt_f64(p.x_split));
    }
    if p.y_split != 0.0 {
        a(out, "ySplit", &fmt_f64(p.y_split));
    }
    a_opt(out, "topLeftCell", p.top_left_cell.as_ref());
    a_opt(out, "activePane", p.active_pane.as_ref());
    match p.state {
        PaneState::Split => {}
        PaneState::Frozen => a(out, "state", "frozen"),
        PaneState::FrozenSplit => a(out, "state", "frozenSplit"),
    }
    out.push_str("/>");
}

/// §18.3.1.81 sheetFormatPr.
fn write_format(out: &mut String, ws: &Worksheet) {
    let f = &ws.format;
    if *f == bo_model::sheet::SheetFormat::default() {
        return;
    }
    out.push_str("<sheetFormatPr");
    a_opt(out, "baseColWidth", f.base_col_width.as_ref());
    a_optf(out, "defaultColWidth", f.default_col_width);
    // `defaultRowHeight` is required by the schema.
    a(
        out,
        "defaultRowHeight",
        &fmt_f64(f.default_row_height.unwrap_or(15.0)),
    );
    a_true(out, "customHeight", f.custom_height);
    a_true(out, "zeroHeight", f.zero_height);
    if f.outline_level_row > 0 {
        a(out, "outlineLevelRow", &f.outline_level_row.to_string());
    }
    if f.outline_level_col > 0 {
        a(out, "outlineLevelCol", &f.outline_level_col.to_string());
    }
    a_raw(out, &f.attrs);
    out.push_str("/>");
}

/// §18.3.1.80 sheetData.
fn write_sheet_data(out: &mut String, ws: &Worksheet, sst: &mut SharedStrings) {
    let rows: BTreeSet<u32> = ws
        .cells
        .keys()
        .map(|(r, _)| *r)
        .chain(ws.rows.keys().copied())
        .collect();
    if rows.is_empty() {
        out.push_str("<sheetData/>");
        return;
    }
    out.push_str("<sheetData>");
    for row in rows {
        out.push_str("<row");
        a(out, "r", &(row + 1).to_string());
        if let Some(info) = ws.rows.get(&row) {
            if let Some(s) = info.style {
                a(out, "s", &s.to_string());
                a(out, "customFormat", "1");
            }
            a_optf(out, "ht", info.height);
            a_true(out, "hidden", info.hidden);
            a_true(out, "customHeight", info.custom_height);
            if info.outline_level > 0 {
                a(out, "outlineLevel", &info.outline_level.to_string());
            }
            a_true(out, "collapsed", info.collapsed);
            a_true(out, "thickTop", info.thick_top);
            a_true(out, "thickBot", info.thick_bot);
            a_raw(out, &info.attrs);
        }
        let mut cells = ws.cells.range((row, 0)..=(row, u32::MAX)).peekable();
        if cells.peek().is_none() {
            out.push_str("/>");
            continue;
        }
        out.push('>');
        for (&(r, c), cell) in cells {
            write_cell(out, CellRef::new(r, c), cell, sst);
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData>");
}

/// §18.3.1.4 c.
fn write_cell(out: &mut String, at: CellRef, cell: &Cell, sst: &mut SharedStrings) {
    out.push_str("<c");
    a(out, "r", &at.to_string());
    if cell.style != 0 {
        a(out, "s", &cell.style.to_string());
    }
    let has_formula = cell.formula.is_some();
    // §18.18.11 ST_CellType
    let (t, v): (Option<&str>, Option<String>) = match &cell.value {
        CellValue::Empty => (None, None),
        CellValue::Number(n) if n.is_finite() => (None, Some(fmt_f64(*n))),
        CellValue::Number(_) => (Some("e"), Some("#NUM!".into())),
        CellValue::Text(_) | CellValue::RichText(_) if has_formula => {
            (Some("str"), Some(cell.value.as_text().unwrap_or_default()))
        }
        CellValue::Text(_) | CellValue::RichText(_) => {
            (Some("s"), Some(sst.add(&cell.value).to_string()))
        }
        CellValue::Bool(b) => (Some("b"), Some(if *b { "1" } else { "0" }.into())),
        CellValue::Error(e) => (Some("e"), Some(e.as_str().into())),
        CellValue::Date(d) => (Some("d"), Some(d.clone())),
    };
    if let Some(t) = t {
        a(out, "t", t);
    }
    a_opt(out, "cm", cell.cm.as_ref());
    a_opt(out, "vm", cell.vm.as_ref());
    a_true(out, "ph", cell.show_phonetic);
    if cell.formula.is_none() && v.is_none() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    if let Some(f) = &cell.formula {
        out.push_str("<f");
        match &f.kind {
            FormulaKind::Normal => {}
            FormulaKind::Shared { index, range } => {
                a(out, "t", "shared");
                a_opt(out, "ref", range.as_ref());
                a(out, "si", &index.to_string());
            }
            FormulaKind::Array { range } => {
                a(out, "t", "array");
                a(out, "ref", range);
            }
            FormulaKind::DataTable { range } => {
                a(out, "t", "dataTable");
                a(out, "ref", range);
            }
        }
        a_true(out, "ca", f.calc_always);
        a_raw(out, &f.attrs);
        if f.text.is_empty() {
            out.push_str("/>");
        } else {
            // [MS-XLSX] 2.2.2: future functions as _xlfn.NAME, LET/LAMBDA parameters as _xlpm.
            let _ = write!(out, ">{}</f>", escape(&bo_formula::to_storage(&f.text)));
        }
    }
    if let Some(v) = v {
        let enc = if t == Some("str") {
            xstring_encode(&v)
        } else {
            escape(&v)
        };
        if t == Some("str") && needs_preserve(&v) {
            let _ = write!(out, "<v xml:space=\"preserve\">{enc}</v>");
        } else {
            let _ = write!(out, "<v>{enc}</v>");
        }
    }
    out.push_str("</c>");
}

/// §18.3.1.10 cfRule; `ext_id` links the rule to its `x14:cfRule` ([MS-XLSX] `x14:id`).
fn write_cf_rule(out: &mut String, r: &CfRule, ext_id: Option<&str>) {
    let linked;
    let unknown = match ext_id {
        Some(id) => {
            linked = crate::cf_ext::rule_ext_unknown(&r.unknown, id);
            &linked
        }
        None => &r.unknown,
    };
    out.push_str("<cfRule");
    a(out, "type", &r.kind);
    a_opt(out, "dxfId", r.dxf_id.as_ref());
    a(out, "priority", &r.priority.to_string());
    a_true(out, "stopIfTrue", r.stop_if_true);
    a_opt(out, "operator", r.operator.as_ref());
    a_opt(out, "text", r.text.as_ref());
    a_raw(out, &r.attrs);
    out.push('>');
    emit_ordered(
        out,
        &["formula", "colorScale", "dataBar", "iconSet", "extLst"],
        unknown,
        |slot, out| match slot {
            "formula" => {
                for f in &r.formulas {
                    let _ = write!(
                        out,
                        "<formula>{}</formula>",
                        escape(&bo_formula::to_storage(f))
                    );
                }
            }
            "colorScale" => {
                if let Some(cs) = &r.color_scale {
                    out.push_str("<colorScale>");
                    for c in &cs.cfvos {
                        write_cfvo(out, c);
                    }
                    for c in &cs.colors {
                        write_color(out, "color", c);
                    }
                    out.push_str("</colorScale>");
                }
            }
            "dataBar" => {
                if let Some(db) = &r.data_bar {
                    out.push_str("<dataBar");
                    a_opt(out, "minLength", db.min_length.as_ref());
                    a_opt(out, "maxLength", db.max_length.as_ref());
                    a_optb(out, "showValue", db.show_value);
                    out.push('>');
                    for c in &db.cfvos {
                        write_cfvo(out, c);
                    }
                    if let Some(c) = &db.color {
                        write_color(out, "color", c);
                    }
                    out.push_str("</dataBar>");
                }
            }
            "iconSet" => {
                if let Some(is) = &r.icon_set {
                    out.push_str("<iconSet");
                    a_opt(out, "iconSet", is.icon_set.as_ref());
                    a_optb(out, "showValue", is.show_value);
                    a_optb(out, "percent", is.percent);
                    a_optb(out, "reverse", is.reverse);
                    out.push('>');
                    for c in &is.cfvos {
                        write_cfvo(out, c);
                    }
                    out.push_str("</iconSet>");
                }
            }
            _ => {}
        },
    );
    out.push_str("</cfRule>");
}

/// §18.3.1.11 cfvo.
fn write_cfvo(out: &mut String, c: &Cfvo) {
    out.push_str("<cfvo");
    a(out, "type", &c.kind);
    a_opt(out, "val", c.val.as_ref());
    a_optb(out, "gte", c.gte);
    out.push_str("/>");
}

/// §18.7.6 comments.
fn comments_xml(comments: &[Comment], known_authors: &[String]) -> String {
    let mut authors: Vec<&str> = known_authors.iter().map(String::as_str).collect();
    for c in comments {
        if !authors.contains(&c.author.as_str()) {
            authors.push(&c.author);
        }
    }
    let mut out = String::from(XML_DECL);
    let _ = write!(out, "<comments xmlns=\"{SML_NS}\"><authors>");
    for au in &authors {
        let _ = write!(out, "<author>{}</author>", escape(au));
    }
    out.push_str("</authors><commentList>");
    for c in comments {
        let id = authors.iter().position(|x| *x == c.author).unwrap_or(0);
        let _ = write!(out, "<comment ref=\"{}\" authorId=\"{id}\"><text>", c.cell);
        if c.text.len() == 1 && c.text[0].font.is_none() {
            write_t(&mut out, &c.text[0].text);
        } else {
            write_runs(&mut out, &c.text);
        }
        out.push_str("</text></comment>");
    }
    out.push_str("</commentList></comments>");
    out
}

/// §18.5.1.2 table.
fn table_xml(t: &Table) -> String {
    let mut out = String::from(XML_DECL);
    out.push_str("<table");
    root_attrs(&mut out, &t.attrs, false);
    a(&mut out, "id", &t.id.to_string());
    a(&mut out, "name", &t.name);
    a(&mut out, "displayName", &t.display_name);
    a(&mut out, "ref", &t.range.to_string());
    a_opt(&mut out, "headerRowCount", t.header_row_count.as_ref());
    a_opt(&mut out, "totalsRowCount", t.totals_row_count.as_ref());
    a_optb(&mut out, "totalsRowShown", t.totals_row_shown);
    out.push('>');
    emit_ordered(&mut out, TABLE_SCHEMA, &t.unknown, |slot, out| match slot {
        "autoFilter" => {
            if let Some(af) = &t.auto_filter {
                out.push_str(af);
            }
        }
        "tableColumns" => {
            let _ = write!(out, "<tableColumns count=\"{}\">", t.columns.len());
            for c in &t.columns {
                out.push_str("<tableColumn");
                a(out, "id", &c.id.to_string());
                // §18.5.1.3: an ST_Xstring; a line break of the header cell is escaped.
                let name = xstring_encode(&c.name).replace('\n', "_x000a_");
                let _ = write!(out, " name=\"{name}\"");
                a_opt(out, "totalsRowFunction", c.totals_row_function.as_ref());
                a_opt(out, "totalsRowLabel", c.totals_row_label.as_ref());
                a_raw(out, &c.attrs);
                if c.calculated_formula.is_none()
                    && c.totals_row_formula.is_none()
                    && c.unknown.is_empty()
                {
                    out.push_str("/>");
                    continue;
                }
                out.push('>');
                emit_ordered(
                    out,
                    &[
                        "calculatedColumnFormula",
                        "totalsRowFormula",
                        "xmlColumnPr",
                        "extLst",
                    ],
                    &c.unknown,
                    |slot, out| match slot {
                        "calculatedColumnFormula" => {
                            if let Some(f) = &c.calculated_formula {
                                let _ = write!(
                                    out,
                                    "<calculatedColumnFormula>{}</calculatedColumnFormula>",
                                    escape(&bo_formula::to_storage(f))
                                );
                            }
                        }
                        "totalsRowFormula" => {
                            if let Some(f) = &c.totals_row_formula {
                                let _ = write!(
                                    out,
                                    "<totalsRowFormula>{}</totalsRowFormula>",
                                    escape(&bo_formula::to_storage(f))
                                );
                            }
                        }
                        _ => {}
                    },
                );
                out.push_str("</tableColumn>");
            }
            out.push_str("</tableColumns>");
        }
        "tableStyleInfo" => {
            if let Some(s) = &t.style {
                out.push_str("<tableStyleInfo");
                a_opt(out, "name", s.name.as_ref());
                a(
                    out,
                    "showFirstColumn",
                    if s.show_first_column { "1" } else { "0" },
                );
                a(
                    out,
                    "showLastColumn",
                    if s.show_last_column { "1" } else { "0" },
                );
                a(
                    out,
                    "showRowStripes",
                    if s.show_row_stripes { "1" } else { "0" },
                );
                a(
                    out,
                    "showColumnStripes",
                    if s.show_column_stripes { "1" } else { "0" },
                );
                out.push_str("/>");
            }
        }
        _ => {}
    });
    out.push_str("</table>");
    out
}

#[cfg(test)]
mod tests {
    use super::{relative_target, sheet_xml, SharedStrings};

    /// §18.3.1.88: a sheet always has a view, see `sheet_xml`.
    #[test]
    fn a_sheet_without_views_is_written_with_one() {
        let ws = bo_model::sheet::Worksheet::default();
        let xml = sheet_xml(&ws, &mut SharedStrings::default(), &[], &[], None);
        let view = "<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>";
        assert!(xml.contains(view), "{xml}");
    }

    #[test]
    fn relative_targets() {
        assert_eq!(
            relative_target("/xl/worksheets/sheet1.xml", "/xl/drawings/drawing1.xml"),
            "../drawings/drawing1.xml"
        );
        assert_eq!(
            relative_target("/xl/workbook.xml", "/xl/worksheets/sheet1.xml"),
            "worksheets/sheet1.xml"
        );
        assert_eq!(
            relative_target("/", "/docProps/app.xml"),
            "docProps/app.xml"
        );
        assert_eq!(
            relative_target("/xl/workbook.xml", "/customXml/item1.xml"),
            "../customXml/item1.xml"
        );
    }
}
