//! Drawings of a workbook that comes from another format (`.xlsb`, whose drawings are the same
//! DrawingML parts as those of an `.xlsx`; §20.5).

use bo_model::sheet::{
    Chart, ChartAnchor, OpaquePart, OpaqueRel, PivotCache, RawXml, SheetKind, SheetView, Workbook,
    Worksheet,
};
use bo_opc::{Package, Relationship, TargetMode};

use crate::chart_write::{
    anchor_xml, chart_space_xml, drawing_xml, CT_CHART, CT_DRAWING, REL_CHART, REL_DRAWING,
};
use crate::pivot_write::{REL_PIVOT_CACHE_DEFINITION, REL_PIVOT_TABLE};

/// The part of the sheet itself is not there; only its folder matters.
const SHEET: &str = "/xl/worksheets/sheet.xml";

/// Gives the sheet `sheet` the drawing `name`, one of `parts`. The parts (the drawing, its
/// charts and pictures and their relationships) are kept as they are, and what the program
/// shows is read from them.
pub fn attach_drawing(wb: &mut Workbook, sheet: usize, name: &str, parts: Vec<OpaquePart>) {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return;
    };
    let id = "rIdDrawing1";
    let mut pkg = Package::new();
    for p in &parts {
        pkg.put_part(&p.name, p.data.clone());
    }
    let rels = [Relationship {
        id: id.into(),
        rel_type: REL_DRAWING.into(),
        target: name.into(),
        mode: TargetMode::Internal,
    }];
    ws.charts = crate::chart::read_charts(&pkg, SHEET, &rels);
    ws.diagrams = crate::chart::read_diagrams(&pkg, SHEET, &rels);
    ws.shape_groups = crate::group::read_groups(&pkg, SHEET, &rels);
    let keys: Vec<String> = ws.shape_groups.iter().map(|g| g.key.clone()).collect();
    for key in keys {
        crate::group::link_charts(ws, &key);
    }
    crate::draw_order::read(&pkg, SHEET, &rels, ws);
    ws.rels.push(OpaqueRel {
        id: id.into(),
        rel_type: REL_DRAWING.into(),
        target: name.into(),
        external: false,
    });
    ws.unknown.push(RawXml {
        after: "drawing".into(),
        xml: format!(r#"<drawing r:id="{id}"/>"#),
    });
    for p in parts {
        let known = |o: &OpaquePart| o.name.eq_ignore_ascii_case(&p.name);
        if !wb.opaque.parts.iter().any(known) {
            wb.opaque.parts.push(p);
        }
    }
}

/// Gives the workbook the pivot caches `caches` (number and definition part) and its sheets the
/// pivot tables `tables` (number of the sheet and part), all among `parts` (§18.10). The parts are
/// kept as they are, and what the program shows is read from them.
pub fn attach_pivots(
    wb: &mut Workbook,
    parts: Vec<OpaquePart>,
    caches: &[(u32, String)],
    tables: &[(usize, String)],
) {
    let mut pkg = Package::new();
    for p in &parts {
        pkg.put_part(&p.name, p.data.clone());
    }
    let date1904 = wb.date1904;
    for (k, (id, part)) in caches.iter().enumerate() {
        let rel_id = format!("rIdPivotCache{}", k + 1);
        let mut cache = PivotCache {
            cache_id: *id,
            rel_id: rel_id.clone(),
            part: part.clone(),
            ..PivotCache::default()
        };
        crate::pivot::read_cache_definition(&pkg, &mut cache, &wb.styles, date1904);
        wb.pivot_caches.push(cache);
        wb.opaque.workbook_rels.push(OpaqueRel {
            id: rel_id,
            rel_type: REL_PIVOT_CACHE_DEFINITION.into(),
            target: part.clone(),
            external: false,
        });
    }
    for (k, (sheet, part)) in tables.iter().enumerate() {
        let Some(ws) = wb.sheets.get_mut(*sheet) else {
            continue;
        };
        let id = format!("rIdPivotTable{}", k + 1);
        let rels = [Relationship {
            id: id.clone(),
            rel_type: REL_PIVOT_TABLE.into(),
            target: part.clone(),
            mode: TargetMode::Internal,
        }];
        let read = crate::pivot::read_sheet_pivots(&pkg, SHEET, &rels, &wb.pivot_caches);
        ws.pivots.extend(read);
        ws.rels.push(OpaqueRel {
            id,
            rel_type: REL_PIVOT_TABLE.into(),
            target: part.clone(),
            external: false,
        });
    }
    wb.opaque.parts.extend(parts);
}

/// What a slicer or timeline part belongs to; each kind has a list of its own in the `extLst` of
/// the workbook and of a sheet ([MS-XLSX] §2.3.2, §2.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    /// Slicers of pivot tables.
    Pivot,
    /// Slicers of tables.
    Table,
    /// Timelines.
    Timeline,
}

/// Gives the workbook the slicer and timeline caches `caches` and its sheets the parts with
/// slicers and timelines `sheets` (number of the sheet and part), all among `parts`. Comes after
/// the tables, pivot tables and drawings they belong to. The parts are kept as they are, and
/// what the program shows is read from them. The frames `gone` (number of the sheet and name)
/// have no slicer and are taken out of the drawings.
pub fn attach_slicers(
    wb: &mut Workbook,
    parts: Vec<OpaquePart>,
    caches: &[(String, FilterKind)],
    sheets: &[(usize, String, FilterKind)],
    gone: &[(usize, String)],
) {
    const BOOK: &str = "/xl/workbook.xml";
    let count = wb.sheets.len();
    for (sheet, name) in gone.iter().filter(|(s, _)| *s < count) {
        crate::slicer::remove_frame(wb, *sheet, "slicer", name);
    }
    wb.opaque.parts.extend(parts);
    for (k, (part, kind)) in caches.iter().enumerate() {
        let id = format!("rIdFilterCache{}", k + 1);
        let (rel_type, ext) = match kind {
            FilterKind::Timeline => (
                crate::timeline::REL_TIMELINE_CACHE,
                crate::timeline::workbook_ext(&id),
            ),
            kind => (
                crate::slicer::REL_SLICER_CACHE,
                crate::slicer::workbook_ext(&id, *kind == FilterKind::Table),
            ),
        };
        wb.unknown = crate::slicer::with_ext_item(&wb.unknown, &ext);
        wb.opaque.workbook_rels.push(OpaqueRel {
            id,
            rel_type: rel_type.into(),
            target: part.clone(),
            external: false,
        });
    }
    for (k, (sheet, part, kind)) in sheets.iter().enumerate() {
        let Some(ws) = wb.sheets.get_mut(*sheet) else {
            continue;
        };
        let id = format!("rIdFilter{}", k + 1);
        let (rel_type, ext) = match kind {
            FilterKind::Timeline => (
                crate::timeline::REL_TIMELINE,
                crate::timeline::sheet_ext(&id),
            ),
            kind => (
                crate::slicer::REL_SLICER,
                crate::slicer::sheet_ext(&id, *kind == FilterKind::Table),
            ),
        };
        ws.unknown = crate::slicer::with_ext_item(&ws.unknown, &ext);
        ws.rels.push(OpaqueRel {
            id,
            rel_type: rel_type.into(),
            target: part.clone(),
            external: false,
        });
    }
    let mut pkg = Package::new();
    for p in &wb.opaque.parts {
        pkg.put_part(&p.name, p.data.clone());
    }
    let links = |rels: &[OpaqueRel]| -> Vec<Relationship> {
        rels.iter()
            .filter(|r| !r.external)
            .map(|r| Relationship {
                id: r.id.clone(),
                rel_type: r.rel_type.clone(),
                target: r.target.clone(),
                mode: TargetMode::Internal,
            })
            .collect()
    };
    let book = crate::write::bo_opc_rels_xml(&links(&wb.opaque.workbook_rels));
    pkg.put_part(&bo_opc::rels_part_name(BOOK), book.into_bytes());
    let mut seen: Vec<usize> = sheets.iter().map(|s| s.0).collect();
    seen.dedup();
    for i in seen {
        let Some(ws) = wb.sheets.get_mut(i) else {
            continue;
        };
        let rels = links(&ws.rels);
        let tables: Vec<&bo_model::sheet::Table> = ws.tables.iter().collect();
        ws.slicers = crate::slicer::read_slicers(&pkg, BOOK, SHEET, &rels, &tables);
        ws.timelines = crate::timeline::read_timelines(&pkg, BOOK, SHEET, &rels);
        crate::draw_order::read(&pkg, SHEET, &rels, ws);
    }
}

const REL_CHART_SHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet";
const CT_CHART_SHEET: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml";
/// The chart of a chart sheet when the file does not say how large it is: a landscape page
/// inside its margins, as spreadsheet programs write it.
const PAGE: (i64, i64) = (9_289_473, 6_061_364);

/// Shows the chart of the chart sheet in `part` on `ws`, on a page without cells
/// (§18.3.1.12 chartsheet).
pub(crate) fn show_chart_sheet(pkg: &Package, part: &str, ws: &mut Worksheet) {
    let rels = pkg.relationships(part).unwrap_or_default();
    ws.charts = crate::chart::read_charts(pkg, part, &rels);
    for c in &mut ws.charts {
        c.anchor = ChartAnchor::Absolute;
        c.pos = c.pos.or(Some((0, 0)));
        c.ext = c.ext.filter(|e| e.0 > 0 && e.1 > 0).or(Some(PAGE));
    }
    ws.views = vec![SheetView {
        show_grid_lines: Some(false),
        show_headers: Some(false),
        ..SheetView::default()
    }];
}

/// Makes the sheet `sheet` a chart sheet: with the drawing `parts` (the first is the drawing
/// itself), else with `chart`. Its colour stays.
pub fn attach_chart_sheet(
    wb: &mut Workbook,
    sheet: usize,
    parts: Vec<OpaquePart>,
    chart: Option<&Chart>,
) {
    let Some(color) = wb.sheets.get(sheet).map(|ws| ws.props.tab_color.clone()) else {
        return;
    };
    let part = format!("/xl/chartsheets/legacy{}.xml", sheet + 1);
    let mut parts = parts;
    if let (true, Some(chart)) = (parts.is_empty(), chart) {
        let chart = Chart {
            anchor: ChartAnchor::Absolute,
            pos: Some((0, 0)),
            ext: Some(PAGE),
            ..chart.clone()
        };
        let drawing = format!("/xl/drawings/legacyChart{}.xml", sheet + 1);
        let space = format!("/xl/charts/legacyChart{}.xml", sheet + 1);
        parts = vec![
            opaque(
                &drawing,
                CT_DRAWING,
                drawing_xml(&anchor_xml(&chart, 2, "rId1")),
            ),
            rels_of(&drawing, REL_CHART, &space),
            opaque(&space, CT_CHART, chart_space_xml(&chart)),
        ];
    }
    let Some(drawing) = parts.first().map(|p| p.name.clone()) else {
        return;
    };
    let mut tab = String::new();
    if let Some(c) = color {
        crate::styles::write_color(&mut tab, "tabColor", &c);
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<chartsheet xmlns=\"{SML}\" xmlns:r=\"{REL}\"><sheetPr>{tab}</sheetPr><sheetViews><sheetView workbookViewId=\"0\" zoomToFit=\"1\"/></sheetViews><drawing r:id=\"rId1\"/></chartsheet>"
    );
    parts.push(opaque(&part, CT_CHART_SHEET, xml));
    parts.push(rels_of(&part, REL_DRAWING, &drawing));
    let mut pkg = Package::new();
    for p in &parts {
        pkg.put_part(&p.name, p.data.clone());
    }
    let ws = &mut wb.sheets[sheet];
    show_chart_sheet(&pkg, &part, ws);
    ws.kind = SheetKind::Opaque {
        rel_type: REL_CHART_SHEET.into(),
        part,
    };
    for p in parts {
        let known = |o: &OpaquePart| o.name.eq_ignore_ascii_case(&p.name);
        if !wb.opaque.parts.iter().any(known) {
            wb.opaque.parts.push(p);
        }
    }
}

const SML: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn opaque(name: &str, content_type: &str, data: String) -> OpaquePart {
    OpaquePart {
        name: name.to_owned(),
        content_type: Some(content_type.to_owned()),
        data: data.into_bytes(),
    }
}

fn rels_of(part: &str, rel_type: &str, target: &str) -> OpaquePart {
    OpaquePart {
        name: bo_opc::rels_part_name(part),
        content_type: None,
        data: crate::pivot_write::single_rels_xml(rel_type, target).into_bytes(),
    }
}
