//! Pictures with an artistic effect whose original ([MS-ODRAWXML] `a14:imgLayer@r:embed`)
//! is a part BlueOffice cannot draw (an HD Photo `.wdp`, as the reference word processor
//! saves it): the original part survives when the picture is edited and saved
//! (layout round 12).
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx, CT_DOCUMENT};
use bo_model::{Block, Document, Emu, RunContent};
use bo_opc::{Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_HDPHOTO: &str = "http://schemas.microsoft.com/office/2007/relationships/hdphoto";

/// A 1 × 1 PNG (the rendered copy).
const PNG: [u8; 69] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
/// Stand-in HD Photo bytes (never decoded).
const WDP: &[u8] = b"II\xbc\x01 not a real JPEG XR stream";

fn docx() -> Vec<u8> {
    let pic = r#"<w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="1905000" cy="1270000"/><wp:docPr id="1" name="Picture 1"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="1" name="Picture 1"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId2"><a:extLst><a:ext uri="{BEBA8EAE-BF5A-486C-A8C5-ECC9F3942E4B}"><a14:imgProps xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main"><a14:imgLayer r:embed="rId3"><a14:imgEffect><a14:artisticPencilGrayscale/></a14:imgEffect></a14:imgLayer></a14:imgProps></a:ext></a:extLst></a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1905000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#;
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r>{pic}</w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#
    );
    let mut p = Package::new();
    p.add_part("/word/document.xml", CT_DOCUMENT, xml.into_bytes())
        .unwrap();
    p.add_part("/word/media/image1.png", "image/png", PNG.to_vec())
        .unwrap();
    p.add_part(
        "/word/media/hdphoto1.wdp",
        "image/vnd.ms-photo",
        WDP.to_vec(),
    )
    .unwrap();
    let rel = |id: &str, t: &str, target: &str| Relationship {
        id: id.into(),
        rel_type: t.into(),
        target: target.into(),
        mode: TargetMode::Internal,
    };
    p.set_relationships(
        "/",
        &[rel("rId1", REL_OFFICE_DOCUMENT, "/word/document.xml")],
    );
    p.set_relationships(
        "/word/document.xml",
        &[
            rel("rId2", REL_IMAGE, "media/image1.png"),
            rel("rId3", REL_HDPHOTO, "media/hdphoto1.wdp"),
        ],
    );
    p.write().unwrap()
}

fn picture(doc: &mut Document) -> &mut bo_model::Image {
    let Some(Block::Paragraph(p)) = doc.sections[0].blocks.first_mut() else {
        panic!("no paragraph");
    };
    p.runs
        .iter_mut()
        .flat_map(|r| r.content.iter_mut())
        .find_map(|c| match c {
            RunContent::Image(i) => Some(&mut **i),
            _ => None,
        })
        .unwrap()
}

/// The `a14:imgLayer` of the saved document resolves to a part holding the original bytes.
fn layer_part(bytes: &[u8]) -> Option<Vec<u8>> {
    let pkg = Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    let xml = String::from_utf8(pkg.part("/word/document.xml").unwrap().data.clone()).unwrap();
    let at = xml.find("imgLayer r:embed=\"")? + "imgLayer r:embed=\"".len();
    let id = &xml[at..at + xml[at..].find('"')?];
    let rels = pkg.relationships("/word/document.xml").unwrap();
    let r = rels.iter().find(|r| r.id == id)?;
    let target = bo_opc::resolve_target("/word/document.xml", &r.target);
    pkg.part(&target).map(|p| p.data.clone())
}

#[test]
fn undecodable_original_is_kept_when_the_picture_is_edited() {
    let src = docx();
    // Unchanged: written back with its layer.
    let doc = read_docx(&src).unwrap();
    assert_eq!(layer_part(&write_docx(&doc).unwrap()).as_deref(), Some(WDP));
    // Resized: the picture markup is written again; the original part stays.
    let mut doc = read_docx(&src).unwrap();
    let img = picture(&mut doc);
    img.width = Emu(img.width.0 * 2);
    img.height = Emu(img.height.0 * 2);
    let out = write_docx(&doc).unwrap();
    assert_eq!(layer_part(&out).as_deref(), Some(WDP));
    // And again after a second open / edit / save.
    let mut again = read_docx(&out).unwrap();
    picture(&mut again).width = Emu(1_000_000);
    assert_eq!(
        layer_part(&write_docx(&again).unwrap()).as_deref(),
        Some(WDP)
    );
}
