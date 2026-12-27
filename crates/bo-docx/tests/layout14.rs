//! Layout round 14 (docs/ui/REPORT.md "Dàn trang vòng 14"): cell-level content controls,
//! the document grid, snapToGrid, doNotExpandShiftReturn and the effect extent of anchored
//! objects are read, and kept when the parts are written again from the model.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx};
use bo_model::{Block, Document, RunContent};

fn corpus(name: &str) -> Document {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/doc")
        .join(name);
    read_docx(&std::fs::read(p).unwrap()).unwrap()
}

/// Rewritten from the model (no source package), read again.
fn regenerated(d: &Document) -> Document {
    let mut d = d.clone();
    d.source = None;
    read_docx(&write_docx(&d).unwrap()).unwrap()
}

fn tables(d: &Document) -> Vec<&bo_model::Table> {
    d.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .filter_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// §17.5.2.32 sdt around a cell (CT_SdtCell): the cells are read with their controls.
#[test]
fn cell_content_controls_keep_their_cells() {
    let d = corpus("r14-25-content-controls-table-repeat.docx");
    let t = tables(&d)[0];
    assert_eq!(t.rows.len(), 5);
    for row in &t.rows {
        assert_eq!(row.cells.len(), 3);
    }
    assert_eq!(t.rows[1].cells[0].props.controls.len(), 1);
    assert!(t.rows[1].cells[0].blocks[0]
        .as_paragraph()
        .unwrap()
        .plain_text()
        .starts_with("Mục 1"));
    let again = regenerated(&d);
    let t2 = tables(&again)[0];
    assert_eq!(t2.rows[1].cells.len(), 3);
    assert_eq!(
        t2.rows[1].cells[2].props.controls,
        t.rows[1].cells[2].props.controls
    );
}

/// §17.6.5 docGrid with a type, §17.3.1.32 snapToGrid, doNotExpandShiftReturn.
#[test]
fn grid_and_compat_settings_round_trip() {
    let d = corpus("r14-22-doc-grid-lines-only.docx");
    let g = d.sections[0].layout.doc_grid.unwrap();
    assert_eq!(g.kind, bo_model::DocGridType::Lines);
    assert_eq!(g.line_pitch.0, 465);
    assert_eq!(regenerated(&d).sections[0].layout.doc_grid, Some(g));

    let d = Document {
        sections: vec![bo_model::Section::new(vec![Block::Paragraph(
            bo_model::Paragraph::new(
                bo_model::ParaProps {
                    snap_to_grid: Some(false),
                    ..Default::default()
                },
                vec![bo_model::Run::text("x", bo_model::RunProps::default())],
            ),
        )])],
        do_not_expand_shift_return: true,
        ..Default::default()
    };
    let again = regenerated(&d);
    assert!(again.do_not_expand_shift_return);
    assert_eq!(
        again.sections[0].blocks[0]
            .as_paragraph()
            .unwrap()
            .props
            .snap_to_grid,
        Some(false)
    );
}

/// §20.4.2.6 effectExtent of an anchored text box.
#[test]
fn anchor_effect_extent_is_read_and_written() {
    let d = corpus("r13-29-thong-bao-khung-vien.docx");
    let effect = |d: &Document| {
        d.sections
            .iter()
            .flat_map(|s| &s.blocks)
            .filter_map(Block::as_paragraph)
            .flat_map(|p| &p.runs)
            .flat_map(|r| &r.content)
            .find_map(|c| match c {
                RunContent::Image(i) => i.anchor.as_ref().map(|a| a.effect),
                _ => None,
            })
    };
    let e = effect(&d).unwrap();
    assert_eq!(e[2].0, 12_700);
    assert_eq!(effect(&regenerated(&d)), Some(e));
}

/// §17.15.1.21 compat: the options of an opened `.doc`, before the compatSetting elements.
#[test]
fn options_of_an_older_file_are_written() {
    let doc = Document {
        compat_mode: Some(11),
        compat_options: ["doNotExpandShiftReturn", "splitPgBreakAndParaMark"]
            .map(String::from)
            .into(),
        ..Document::default()
    };
    let bytes = write_docx(&doc).unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let settings = String::from_utf8(pkg.part("/word/settings.xml").unwrap().data.clone()).unwrap();
    let options =
        "<w:compat><w:doNotExpandShiftReturn/><w:splitPgBreakAndParaMark/><w:compatSetting ";
    assert!(settings.contains(options), "{settings}");
    let back = read_docx(&bytes).unwrap();
    assert_eq!(back.compat_mode, Some(11));
    assert!(back.do_not_expand_shift_return);
}
