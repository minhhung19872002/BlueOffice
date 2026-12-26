//! Table style parts (ECMA-376 Part 1, §17.7.6.6 tblStylePr): read for the layout and written
//! back as they were, also when the style itself changes.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx, CT_DOCUMENT, CT_STYLES};
use bo_model::table_style::TablePartKind as K;
use bo_model::Color;
use bo_opc::{Limits, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT, REL_STYLES};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

const HEAD: &str = r#"<w:tblStylePr w:type="firstRow"><w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:bCs/></w:rPr><w:tblPr/><w:tcPr><w:tcBorders><w:bottom w:val="single" w:sz="18" w:space="0" w:color="4F81BD" w:themeColor="accent1"/></w:tcBorders><w:shd w:val="clear" w:color="auto" w:fill="D3DFEE" w:themeFill="accent1" w:themeFillTint="3F"/></w:tcPr></w:tblStylePr>"#;
const BAND: &str = r#"<w:tblStylePr w:type="band1Horz"><w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="EEEEEE"/></w:tcPr></w:tblStylePr>"#;
const CELLS: &str = r#"<w:tcPr><w:vAlign w:val="center"/></w:tcPr>"#;

fn docx() -> Vec<u8> {
    let mut p = Package::new();
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {NS}><w:body><w:p/></w:body></w:document>"#
    );
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:styles {NS}><w:style w:type="table" w:styleId="Grid"><w:name w:val="Grid"/><w:tblPr><w:tblStyleRowBandSize w:val="1"/></w:tblPr>{CELLS}{HEAD}{BAND}</w:style></w:styles>"#
    );
    p.add_part("/word/document.xml", CT_DOCUMENT, doc.into_bytes())
        .unwrap();
    p.add_part("/word/styles.xml", CT_STYLES, styles.into_bytes())
        .unwrap();
    p.set_relationships(
        "/",
        &[Relationship {
            id: "rId1".into(),
            rel_type: REL_OFFICE_DOCUMENT.into(),
            target: "/word/document.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    p.set_relationships(
        "/word/document.xml",
        &[Relationship {
            id: "rId1".into(),
            rel_type: REL_STYLES.into(),
            target: "styles.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    p.write().unwrap()
}

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
}

#[test]
fn parts_are_read_and_written_back_verbatim() {
    let mut doc = read_docx(&docx()).unwrap();
    let style = doc.styles.table_style("Grid").unwrap();
    assert_eq!((style.row_band, style.col_band), (1, 0));
    let kinds: Vec<_> = style.parts.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, [K::Whole, K::FirstRow, K::Band1Horz]);
    let head = &style.parts[1];
    assert_eq!(head.rpr.bold, Some(true));
    let fill = Color {
        r: 0xD3,
        g: 0xDF,
        b: 0xEE,
    };
    assert_eq!(head.cell.shading, Some(fill));
    let line = head.cell.borders.as_ref().unwrap().bottom.as_ref().unwrap();
    assert_eq!(line.size, 18);
    for renamed in [false, true] {
        if renamed {
            let s = doc.styles.styles.iter_mut().find(|s| s.id == "Grid");
            s.unwrap().name = "Other".into();
        }
        let out = part(&write_docx(&doc).unwrap(), "/word/styles.xml");
        assert!(out.contains(&format!("{CELLS}{HEAD}{BAND}")), "{out}");
    }
}

#[test]
fn a_changed_part_is_written_from_the_model_and_the_others_verbatim() {
    let mut doc = read_docx(&docx()).unwrap();
    let st = &mut doc.styles.styles[0];
    let head = st
        .table_parts
        .iter_mut()
        .find(|p| p.kind == K::FirstRow)
        .unwrap();
    head.cell.shading = Color::from_hex("112233");
    let mut last = bo_model::table_style::TablePart::new(K::LastRow);
    last.rpr.italic = Some(true);
    st.table_parts.push(last);
    let bytes = write_docx(&doc).unwrap();
    let xml = part(&bytes, "/word/styles.xml");
    assert!(xml.contains(CELLS) && xml.contains(BAND), "{xml}");
    assert!(!xml.contains("D3DFEE") && xml.contains("112233"), "{xml}");
    // What the model does not hold of the part stays, in schema order.
    assert!(xml.contains("<w:tblPr/><w:tcPr>"), "{xml}");
    assert!(
        xml.contains(r#"<w:tblStylePr w:type="lastRow"><w:rPr><w:i/>"#),
        "{xml}"
    );
    let back = read_docx(&bytes).unwrap();
    assert_eq!(back.styles.styles[0].table_parts, st_parts(&doc));
}

fn st_parts(d: &bo_model::Document) -> Vec<bo_model::table_style::TablePart> {
    d.styles.styles[0].table_parts.clone()
}
