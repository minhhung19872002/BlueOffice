//! The source XML of a picture, chart or canvas is kept when the paragraph around it changes:
//! what is only nested in its frame does not count as a change (§20.1.2.2.19 graphicFrameLocks,
//! §20.1.2.2.31 picLocks).
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx, CT_DOCUMENT};
use bo_model::{Block, Document, Emu, Image, RunContent};
use bo_opc::{Limits, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT};

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0, 5, 0, 1, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0, 0,
    0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CHART: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:layout/></c:plotArea></c:chart></c:chartSpace>"#;

/// A document whose only paragraph holds `drawing` and the word "text".
fn open(drawing: &str) -> Document {
    let xml = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="{REL}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wpc="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body><w:p><w:r>{drawing}</w:r><w:r><w:t>text</w:t></w:r></w:p></w:body></w:document>"#
    );
    let mut p = Package::new();
    p.add_part("/word/document.xml", CT_DOCUMENT, xml.into_bytes())
        .unwrap();
    p.add_part("/word/media/image1.png", "image/png", PNG.to_vec())
        .unwrap();
    p.add_part(
        "/word/charts/chart1.xml",
        "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
        CHART.as_bytes().to_vec(),
    )
    .unwrap();
    let rel = |id: &str, kind: &str, target: &str, mode| Relationship {
        id: id.into(),
        rel_type: kind.into(),
        target: target.into(),
        mode,
    };
    p.set_relationships(
        "/",
        &[rel(
            "rId1",
            REL_OFFICE_DOCUMENT,
            "/word/document.xml",
            TargetMode::Internal,
        )],
    );
    p.set_relationships(
        "/word/document.xml",
        &[
            rel(
                "rId1",
                &format!("{REL}/image"),
                "media/image1.png",
                TargetMode::Internal,
            ),
            rel(
                "rId2",
                &format!("{REL}/chart"),
                "charts/chart1.xml",
                TargetMode::Internal,
            ),
            rel(
                "rId3",
                &format!("{REL}/hyperlink"),
                "https://example.com/",
                TargetMode::External,
            ),
        ],
    );
    read_docx(&p.write().unwrap()).unwrap()
}

fn image(d: &mut Document) -> &mut Image {
    let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
        panic!("paragraph")
    };
    p.runs
        .iter_mut()
        .flat_map(|r| &mut r.content)
        .find_map(|c| match c {
            RunContent::Image(i) => Some(&mut **i),
            _ => None,
        })
        .unwrap()
}

/// `word/document.xml` after "text" became "edited".
fn edited(mut d: Document) -> String {
    let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
        panic!("paragraph")
    };
    p.runs[1].content = vec![RunContent::Text("edited".into())];
    let out = Package::read(&write_docx(&d).unwrap(), &Limits::default()).unwrap();
    let xml = String::from_utf8(out.part("/word/document.xml").unwrap().data.clone()).unwrap();
    assert!(xml.contains("edited"));
    // A picture on a canvas gets a relationship of its own: the same picture under another id.
    let rels = out.relationships("/word/document.xml").unwrap();
    let (_, id) = xml.split_once("r:embed=\"").unwrap_or(("", "rId1\""));
    let id = id.split('"').next().unwrap();
    if xml.contains("r:embed=") {
        let rel = rels.iter().find(|r| r.id == id).unwrap();
        let name = rel.target.rsplit('/').next().unwrap();
        let part = out.part(&format!("/word/media/{name}")).unwrap();
        assert_eq!(part.data, PNG, "{id}");
    }
    xml.replace(&format!("r:embed=\"{id}\""), "r:embed=\"rId1\"")
}

const EXT: &str =
    r#"<a:extLst><a:ext uri="{28A0092B-C50C-407E-A947-70E740481C1C}"><a:x/></a:ext></a:extLst>"#;

/// A picture of 1000 × 800 whose own frame has `locks`, its picture `pic_locks`.
fn picture(locks: &str, pic_locks: &str) -> String {
    format!(
        r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="100000" cy="80000"/><wp:docPr id="7" name="Logo" title="Title" descr="d"><a:hlinkClick r:id="rId3"/></wp:docPr><wp:cNvGraphicFramePr>{locks}</wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="7" name="logo.png"/><pic:cNvPicPr>{pic_locks}</pic:cNvPicPr></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId1">{EXT}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="90000" cy="70000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

#[test]
fn locks_of_the_picture_are_not_those_of_its_frame() {
    for (own, lock) in [
        ("<a:graphicFrameLocks/>", None),
        (r#"<a:graphicFrameLocks noGrp="1"/>"#, None),
        (r#"<a:graphicFrameLocks noChangeAspect="0"/>"#, Some(false)),
        ("<a:graphicFrameLocks noChangeAspect='1'/>", Some(true)),
        ("", None),
    ] {
        let drawing = picture(own, r#"<a:picLocks noChangeAspect="1"/>"#);
        let mut d = open(&drawing);
        assert_eq!(image(&mut d).lock_aspect(), lock, "{own}");
        let xml = edited(d);
        assert!(xml.contains(&drawing), "{own}: {xml}");
    }
}

#[test]
fn a_changed_lock_or_size_is_written() {
    let drawing = picture(
        "<a:graphicFrameLocks/>",
        r#"<a:picLocks noChangeAspect="1"/>"#,
    );
    let mut d = open(&drawing);
    image(&mut d).set_lock_aspect(Some(true));
    assert!(edited(d).contains(r#"noChangeAspect="1"/></wp:cNvGraphicFramePr>"#));
    // The new size is one the picture inside the frame has.
    let mut d = open(&drawing);
    (image(&mut d).width, image(&mut d).height) = (Emu(90_000), Emu(70_000));
    let xml = edited(d);
    assert!(
        xml.contains(r#"<wp:extent cx="90000" cy="70000"/>"#),
        "{xml}"
    );
}

#[test]
fn a_chart_keeps_its_frame() {
    let drawing = r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="100000" cy="80000"/><wp:docPr id="7" name="Sales" title="Title"><a:hlinkClick r:id="rId3"/></wp:docPr><wp:cNvGraphicFramePr><a:graphicFrameLocks/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId2"/></a:graphicData></a:graphic></wp:inline></w:drawing>"#;
    let d = open(drawing);
    assert!(edited(d).contains(drawing));
}

/// A picture and a chart frame on a canvas, both with locks of their own.
#[test]
fn a_canvas_keeps_what_is_on_it() {
    let pic = r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="8" name="on.png"/><pic:cNvPicPr><a:picLocks noChangeAspect="1"/></pic:cNvPicPr></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="5000" cy="4000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#;
    let chart = r#"<wpg:graphicFrame><wpg:cNvPr id="9" name="Chart 9"/><wpg:cNvFrPr><a:graphicFrameLocks noChangeAspect="1"/></wpg:cNvFrPr><wpg:xfrm><a:off x="0" y="0"/><a:ext cx="5000" cy="4000"/></wpg:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId2"/></a:graphicData></a:graphic></wpg:graphicFrame>"#;
    for inner in [pic, chart] {
        let drawing = format!(
            r#"<mc:AlternateContent><mc:Choice Requires="wpc"><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="100000" cy="80000"/><wp:docPr id="7" name="Canvas 7" title="Title"><a:hlinkClick r:id="rId3"/></wp:docPr><wp:cNvGraphicFramePr><a:graphicFrameLocks/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"><wpc:wpc><wpc:bg/><wpc:whole/>{inner}</wpc:wpc></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:t>x</w:t></mc:Fallback></mc:AlternateContent>"#
        );
        let mut d = open(&drawing);
        assert_eq!(image(&mut d).lock_aspect(), None);
        let xml = edited(d);
        assert!(xml.contains(&drawing), "{xml}");
    }
}
