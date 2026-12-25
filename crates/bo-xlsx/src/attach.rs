//! Drawings of a workbook that comes from another format (`.xlsb`, whose drawings are the same
//! DrawingML parts as those of an `.xlsx`; §20.5).

use bo_model::sheet::{OpaquePart, OpaqueRel, RawXml, Workbook};
use bo_opc::{Package, Relationship, TargetMode};

use crate::chart_write::REL_DRAWING;

/// Gives the sheet `sheet` the drawing `name`, one of `parts`. The parts (the drawing, its
/// charts and pictures and their relationships) are kept as they are, and what the program
/// shows is read from them.
pub fn attach_drawing(wb: &mut Workbook, sheet: usize, name: &str, parts: Vec<OpaquePart>) {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return;
    };
    // The part of the sheet itself is not there; only its folder matters.
    const SHEET: &str = "/xl/worksheets/sheet.xml";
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
