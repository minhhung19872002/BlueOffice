//! Workbooks of the binary formats ([MS-XLS], [MS-XLSB], read by `bo-binary`) → sheet model.

use super::{chart_caches, notes_cmd};
use bo_model::sheet::{
    Cell, CellError, CellRange, CellRef, CellValue, Chart, Comment, ControlAnchor, DefinedName,
    FormControl, Formula, FormulaKind, OpaquePart, OpaqueRel, RawXml, SheetShapeGroup, TextRun,
    Workbook, Worksheet, DRAW_ORDER_STEP,
};
use bo_sheet::geometry::SheetGeometry;

const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";

/// Text of a cell: plain, or in pieces with fonts of their own.
fn text(plain: String, runs: Vec<TextRun>) -> CellValue {
    if runs.is_empty() {
        CellValue::Text(plain)
    } else {
        CellValue::RichText(runs)
    }
}

pub(super) fn from_legacy(src: bo_binary::Workbook) -> Workbook {
    use bo_binary::CellValue as L;
    let mut wb = Workbook::new();
    wb.date1904 = src.date1904;
    wb.sheets.clear();
    if !src.styles.cell_xfs.is_empty() {
        wb.styles = src.styles;
    }
    if let Some(theme) = src.theme {
        set_theme(&mut wb, theme);
    }
    for (i, ls) in src.sheets.into_iter().enumerate() {
        let mut ws = Worksheet {
            name: ls.name,
            sheet_id: match ls.frame.sheet_id {
                0 => u32::try_from(i + 1).unwrap_or(u32::MAX),
                own => own,
            },
            ..ls.frame
        };
        // One selected tab: the sheet that is shown first.
        if let Some(view) = ws.views.first_mut() {
            view.tab_selected = i == src.active as usize;
        }
        for c in ls.cells {
            let value = match c.value {
                L::Empty => CellValue::Empty,
                L::Number(n) => CellValue::Number(n),
                L::Text(t) => text(t, c.runs),
                L::Bool(b) => CellValue::Bool(b),
                L::Error(e) => CellValue::Error(CellError::parse(&e)),
            };
            // A blank cell counts when it looks unlike the row or column it is in.
            if value == CellValue::Empty && c.style == 0 {
                let row = ws.rows.get(&c.row).and_then(|r| r.style);
                let mut cols = ws.cols.iter();
                let col = cols.find(|k| (k.min..=k.max).contains(&c.col));
                if row.is_none() && col.and_then(|k| k.style).is_none() {
                    continue;
                }
            }
            let mut cell = Cell::new(value);
            cell.style = c.style;
            // Newer functions carry the prefix of their file name (`_xlfn.`).
            // §18.3.1.40 f: an array formula says the cells it fills.
            let kind = c.array.map_or(FormulaKind::Normal, |[r1, r2, c1, c2]| {
                let range = CellRange {
                    first: CellRef::new(r1, c1),
                    last: CellRef::new(r2, c2),
                };
                FormulaKind::Array {
                    range: range.to_string().into(),
                }
            });
            cell.formula = c.formula.map(|f| Formula {
                text: bo_formula::from_storage(&f),
                kind,
                ..Formula::default()
            });
            ws.cells.insert((c.row, c.col), cell);
        }
        for c in ws.tables.iter_mut().flat_map(|t| &mut t.columns) {
            for f in [&mut c.calculated_formula, &mut c.totals_row_formula] {
                *f = f.take().map(|f| bo_formula::from_storage(&f));
            }
        }
        let rules = ws.conditional_formats.iter_mut().flat_map(|f| &mut f.rules);
        let checks = ws.data_validations.iter_mut();
        for f in (rules.flat_map(|r| &mut r.formulas))
            .chain(checks.flat_map(|v| v.formula1.iter_mut().chain(&mut v.formula2)))
        {
            *f = bo_formula::from_storage(f);
        }
        // The shown text is only kept when it is not that of the cell.
        for h in ws.hyperlinks.iter_mut().filter(|h| h.target.is_some()) {
            let first = ws.cells.get(&(h.range.first.row, h.range.first.col));
            if let Some(CellValue::Text(t)) = first.map(|c| &c.value) {
                h.display.take_if(|d| d == t);
            }
        }
        let mut fonts = bo_text::FontManager::new();
        let geom = SheetGeometry::new(&ws, &wb.styles, &mut fonts);
        bo_xlsx::attach_notes(&mut ws, ls.note_boxes.as_deref(), ls.threads.as_deref());
        ws.comments.extend(ls.notes.iter().map(|n| {
            let cell = CellRef::new(n.row, n.col);
            Comment {
                cell,
                author: n.author.clone(),
                text: notes_cmd::xls_runs(n),
                note: Some(notes_cmd::xls_box(n, cell, &geom)),
            }
        }));
        for (k, d) in ls.drawn.iter().enumerate() {
            draw(&mut ws, d, (i, k), &src.images, &geom);
        }
        ws.comments.sort_by_key(|c| (c.cell.row, c.cell.col));
        wb.sheets.push(ws);
        if ls.chart_sheet {
            bo_xlsx::attach_chart_sheet(&mut wb, i, ls.drawing, ls.chart.as_deref());
            continue;
        }
        if let Some(name) = ls.drawing.first().map(|p| p.name.clone()) {
            bo_xlsx::attach_drawing(&mut wb, i, &name, ls.drawing);
        }
    }
    if wb.sheets.is_empty() {
        wb.sheets.push(Worksheet::new("Sheet1"));
    }
    if let Some(data) = src.persons {
        wb.persons = bo_xlsx::read_persons(&data, "person");
    }
    wb.unknown.extend(src.protection);
    if src.active > 0 && (src.active as usize) < wb.sheets.len() {
        // §18.2.1 bookViews
        wb.unknown.push(RawXml {
            after: "workbookProtection".into(),
            xml: format!(
                "<bookViews><workbookView activeTab=\"{}\"/></bookViews>",
                src.active
            ),
        });
    }
    for link in src.links {
        bo_xlsx::extlink::append(&mut wb, link);
    }
    for n in src.names {
        add_name(&mut wb, n);
    }
    let p = src.pivots;
    bo_xlsx::attach_pivots(&mut wb, p.parts, &p.caches, &p.tables);
    let s = src.slicers;
    if !s.caches.is_empty() || !s.gone.is_empty() {
        bo_xlsx::attach_slicers(&mut wb, s.parts, &s.caches, &s.sheets, &s.gone);
    }
    chart_caches(&mut wb, false);
    bo_xlsx::implicit::mark(&mut wb);
    wb
}

/// An object of a `.xls` put on `ws`; `at`: the number of the sheet and its own.
fn draw(
    ws: &mut Worksheet,
    d: &bo_binary::Drawn,
    at: (usize, usize),
    images: &[(String, Vec<u8>)],
    geom: &SheetGeometry,
) {
    let (from, from_off) = notes_cmd::xls_corner(&d.anchor[..4], geom);
    let (to, to_off) = notes_cmd::xls_corner(&d.anchor[4..], geom);
    let z = i64::try_from(at.1).ok().map(|k| (k + 1) * DRAW_ORDER_STEP);
    match &d.object {
        bo_binary::Object::Chart(c) => {
            let mut chart = Chart {
                from,
                from_off,
                to: Some(to),
                to_off,
                z,
                ..(**c).clone()
            };
            bo_xlsx::normalise_chart(&mut chart);
            ws.charts.push(chart);
        }
        bo_binary::Object::Control(c) => ws.form_controls.push(FormControl {
            anchor: ControlAnchor {
                from,
                from_off,
                to,
                to_off,
            },
            placement: notes_cmd::xls_placement(d.keeps_place, d.keeps_size),
            ..(**c).clone()
        }),
        bo_binary::Object::Element(xml) => {
            #[allow(clippy::cast_possible_truncation)]
            let emu = |points: f64| (points * 12_700.0).round() as i64;
            let x = |c: CellRef, off: i64| emu(geom.col_x(c.col)) + off;
            let y = |c: CellRef, off: i64| emu(geom.row_y(c.row)) + off;
            let size = (
                (x(to, to_off.0) - x(from, from_off.0)).max(0),
                (y(to, to_off.1) - y(from, from_off.1)).max(0),
            );
            let grp_sp = d.sized(xml, size);
            let used = |name: &str| grp_sp.contains(&format!("\"{name}\""));
            ws.shape_groups.push(SheetShapeGroup {
                from,
                from_off,
                to: Some(to),
                to_off,
                placement: notes_cmd::xls_placement(d.keeps_place, d.keeps_size),
                hidden: grp_sp
                    .split("<xdr:cNvPr ")
                    .nth(1)
                    .and_then(|t| t.split('>').next())
                    .is_some_and(|t| t.contains(" hidden=\"1\"")),
                key: format!("/xl/shapegroups/legacy{}-{}.xml", at.0 + 1, at.1 + 1),
                images: images.iter().filter(|i| used(&i.0)).cloned().collect(),
                z,
                grp_sp,
                ..SheetShapeGroup::default()
            });
        }
    }
}

/// A defined name; the print area and the titles belong to their sheet (§18.2.5).
fn add_name(wb: &mut Workbook, n: bo_binary::DefinedName) {
    let Some(formula) = n.formula.filter(|f| !f.is_empty()) else {
        return;
    };
    let formula = bo_formula::from_storage(&formula);
    let sheet = n.sheet.and_then(|i| wb.sheets.get_mut(i as usize));
    if n.sheet.is_some() && sheet.is_none() {
        return;
    }
    if n.builtin {
        match (n.name.as_str(), sheet) {
            ("Print_Area", Some(ws)) => {
                ws.print_area.get_or_insert(formula);
                return;
            }
            ("Print_Titles", Some(ws)) => {
                ws.print_titles.get_or_insert(formula);
                return;
            }
            // The range of a filter that is not read, and what is no name of Excel.
            ("_FilterDatabase" | "_Unknown", _) => return,
            _ => {}
        }
    }
    wb.defined_names.push(DefinedName {
        name: if n.builtin {
            format!("_xlnm.{}", n.name)
        } else {
            n.name
        },
        formula,
        local_sheet: n.sheet,
        hidden: n.hidden,
        ..DefinedName::default()
    });
}

/// Takes over the theme part, when it needs no other part (a picture as a fill does).
fn set_theme(wb: &mut Workbook, data: Vec<u8>) {
    const NAME: &str = "/xl/theme/theme1.xml";
    let Some(colors) = bo_xlsx::theme_colors(&data) else {
        return;
    };
    wb.theme = Some(colors);
    let xml = String::from_utf8_lossy(&data);
    if ["r:embed=", "r:id=", "r:link="]
        .iter()
        .any(|a| xml.contains(a))
    {
        return;
    }
    let o = &mut wb.opaque;
    o.parts.retain(|p| p.name != NAME);
    o.workbook_rels.retain(|r| r.rel_type != REL_THEME);
    o.parts.push(OpaquePart {
        name: NAME.into(),
        content_type: Some(CT_THEME.into()),
        data,
    });
    o.workbook_rels.push(OpaqueRel {
        id: "rId1".into(),
        rel_type: REL_THEME.into(),
        target: NAME.into(),
        external: false,
    });
}
