//! What a `.ppt` written by the reference application keeps as `.pptx`: charts with their data,
//! tables, animations. The files are our own corpus decks saved in the old format.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{GraphicContent, ShapeNode};

fn open(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    let info = e.open(bytes, "a.ppt").unwrap();
    assert_eq!(info.name, "a.pptx");
    e
}

fn part(e: &mut Engine, name: &str) -> Vec<u8> {
    let bytes = e.save_pptx().unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    pkg.part(name).unwrap().data.clone()
}

#[test]
fn a_chart_is_a_chart_with_its_workbook() {
    let mut e = open(include_bytes!(
        "../../bo-binary/tests/data/ppt-chart-anim.ppt"
    ));
    assert!(e.lost().is_empty(), "{:?}", e.lost());
    let xml = String::from_utf8(part(&mut e, "/ppt/charts/chart1.xml")).unwrap();
    assert!(!xml.contains("#REF!") && xml.contains("Sheet1!"), "{xml}");
    let book = part(&mut e, "/ppt/embeddings/workbook1.xlsx");
    let wb = bo_xlsx::read_xlsx(&book).unwrap();
    // The data sheet only: the chart sheet of the old object would show the same again.
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(wb.sheets[0].name, "Sheet1");
    assert!(wb.sheets[0].cells.len() > 4);
    // Series after series, which only the newer record of the file says.
    let xml: String = (1..=8)
        .map(|i| String::from_utf8(part(&mut e, &format!("/ppt/slides/slide{i}.xml"))).unwrap())
        .filter(|x| x.contains("<a:chart ") || x.contains("<a:dgm "))
        .collect();
    assert!(xml.contains(r#"bldStep="series""#), "no build by series");
    // Its animations play as before.
    let slides = &e.presentation().unwrap().slides;
    let animated = slides.iter().filter(|s| s.timing.is_some()).count();
    assert_eq!(animated, 4);
}

#[test]
fn tables_are_tables() {
    let e = open(include_bytes!("../../bo-binary/tests/data/ppt-tables.ppt"));
    let slides = &e.presentation().unwrap().slides;
    let tables = slides
        .iter()
        .flat_map(|s| &s.data.shapes)
        .filter(|n| {
            matches!(n, ShapeNode::Frame(f)
                if matches!(f.content, GraphicContent::Table(_)))
        })
        .count();
    assert_eq!(tables, 1);
}
