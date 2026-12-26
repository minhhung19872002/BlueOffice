//! Ink of a document (`w14:contentPart` of a `w:drawing`, [MS-DOCX], [MS-ODRAWXML] §2.1.4):
//! written as an InkML part with a VML fallback, read back as an object whose media is the part.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx};
use bo_drawingml::ink::{InkDoc, NewStroke};
use bo_model::{Anchor, Block, Document, Emu, Image, Paragraph, Run, RunContent, RunProps};
use bo_opc::{Limits, Package};
use std::sync::Arc;

fn stroke(points: &[[f64; 2]], highlighter: bool) -> NewStroke {
    NewStroke {
        points: points.to_vec(),
        pressure: Some(points.iter().map(|_| 0.5).collect()),
        times: Some((0..points.len()).map(|i| i as f64 * 8.0).collect()),
        color: "C00000".into(),
        width: 2.0,
        highlighter,
    }
}

fn ink_image(media: &str) -> Image {
    Image {
        media: media.into(),
        width: Emu(1_270_000),
        height: Emu(635_000),
        anchor: Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(127_000),
            y: Emu(-63_500),
            relative_height: 251_659_264,
            ..Anchor::default()
        }),
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        ole: None,
        label: None,
        src: None,
    }
}

fn document(strokes: &[NewStroke]) -> (Document, String) {
    let name = bo_model::ink::ink_name("/word", 1);
    let mut doc = Document::default();
    doc.media.insert(
        name.clone(),
        Arc::new(InkDoc::from_strokes(strokes).to_bytes()),
    );
    let run = Run {
        props: RunProps::default(),
        content: vec![
            RunContent::Image(Box::new(ink_image(&name))),
            RunContent::Text("Signed here".into()),
        ],
    };
    let p = Paragraph::new(bo_model::ParaProps::default(), vec![run]);
    if doc.sections.is_empty() {
        doc.sections.push(bo_model::Section::default());
    }
    doc.sections[0].blocks = vec![Block::Paragraph(p)];
    (doc, name)
}

/// A part of the package, content types and relationships as text.
fn part(bytes: &[u8], name: &str) -> Option<String> {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    pkg.part(&format!("/{name}"))
        .map(|p| String::from_utf8(p.data.clone()).unwrap())
}

fn has_ink_type(bytes: &[u8], n: usize) -> bool {
    part(bytes, "[Content_Types].xml")
        .unwrap()
        .contains(&format!(
            "PartName=\"/word/ink/ink{n}.xml\" ContentType=\"application/inkml+xml\""
        ))
}

fn targets(bytes: &[u8]) -> Vec<String> {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    let main = pkg.part("/word/document.xml").unwrap();
    pkg.relationships(&main.name)
        .unwrap()
        .iter()
        .map(|r| bo_opc::resolve_target(&main.name, &r.target))
        .collect()
}

fn images(doc: &Document) -> Vec<&Image> {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| &p.runs)
        .flat_map(|r| &r.content)
        .filter_map(|c| match c {
            RunContent::Image(i) => Some(i.as_ref()),
            _ => None,
        })
        .collect()
}

fn image_mut(doc: &mut Document) -> &mut Image {
    let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else {
        panic!("paragraph")
    };
    p.runs
        .iter_mut()
        .flat_map(|r| &mut r.content)
        .find_map(|c| match c {
            RunContent::Image(i) => Some(i.as_mut()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn ink_is_written_as_a_content_part_and_read_back() {
    let (doc, name) = document(&[stroke(&[[0.0, 0.0], [50.0, 20.0], [100.0, 50.0]], false)]);
    let bytes = write_docx(&doc).unwrap();
    let main = part(&bytes, "word/document.xml").unwrap();
    assert!(main.contains("Requires=\"wpi\""), "{main}");
    assert!(main.contains("<w14:contentPart"));
    assert!(main.contains("<v:shape id=\"BlueOfficeInk"));
    assert!(main.contains("strokecolor=\"#C00000\""));
    assert!(has_ink_type(&bytes, 1));
    assert!(targets(&bytes).iter().any(|t| t == "/word/ink/ink1.xml"));

    let back = read_docx(&bytes).unwrap();
    let ink = images(&back);
    assert_eq!(ink.len(), 1);
    assert_eq!(ink[0].media, name);
    assert_eq!((ink[0].width.0, ink[0].height.0), (1_270_000, 635_000));
    let a = ink[0].anchor.as_ref().unwrap();
    assert_eq!((a.x.0, a.y.0), (127_000, -63_500));
    assert_eq!(a.relative_height, 251_659_264);
    assert!(ink[0].label.is_none(), "a made-up name is not the user's");
    let traces = InkDoc::parse(&back.media[&name]).unwrap().traces();
    assert_eq!(traces.len(), 1);
    assert_eq!(traces[0].samples.len(), 3);
    assert_eq!(traces[0].brush.hex(), "C00000");
    assert!(traces[0]
        .samples
        .iter()
        .all(|s| s.f.is_some() && s.t.is_some()));
    // The text around it is untouched, and saving again changes nothing.
    assert!(main.contains("Signed here"));
    let again = write_docx(&back).unwrap();
    assert_eq!(part(&again, "word/document.xml"), Some(main));
    assert_eq!(
        part(&again, "word/ink/ink1.xml"),
        part(&bytes, "word/ink/ink1.xml")
    );
}

#[test]
fn moved_and_turned_ink_is_written_again() {
    let (doc, _) = document(&[stroke(&[[0.0, 0.0], [100.0, 50.0]], true)]);
    let mut back = read_docx(&write_docx(&doc).unwrap()).unwrap();
    let img = image_mut(&mut back);
    img.width = Emu(2_540_000);
    img.rotation = 5_400_000;
    img.anchor.as_mut().unwrap().x = Emu(914_400);
    let bytes = write_docx(&back).unwrap();
    let main = part(&bytes, "word/document.xml").unwrap();
    assert!(main.contains("<w14:xfrm rot=\"5400000\">"), "{main}");
    assert!(main.contains("<wp:posOffset>914400</wp:posOffset>"));
    let again = read_docx(&bytes).unwrap();
    let ink = images(&again);
    assert_eq!(ink[0].width.0, 2_540_000);
    assert_eq!(ink[0].rotation, 5_400_000);
    // The highlighter lets the text below through.
    let t = InkDoc::parse(&again.media[&ink[0].media]).unwrap().traces();
    assert!(t[0].brush.is_highlighter());
}

#[test]
fn erased_ink_leaves_no_part_behind() {
    let (doc, old) = document(&[stroke(&[[0.0, 0.0], [100.0, 50.0]], false)]);
    let mut back = read_docx(&write_docx(&doc).unwrap()).unwrap();
    // Edited: another part takes the place of the first.
    let new = bo_model::ink::ink_name("/word", 2);
    back.media.insert(
        new.clone(),
        Arc::new(InkDoc::from_strokes(&[stroke(&[[0.0, 0.0], [10.0, 5.0]], false)]).to_bytes()),
    );
    image_mut(&mut back).media.clone_from(&new);
    let bytes = write_docx(&back).unwrap();
    assert!(back.media.contains_key(&old));
    assert!(part(&bytes, "word/ink/ink1.xml").is_none());
    assert!(part(&bytes, "word/ink/ink2.xml").is_some());
    assert!(has_ink_type(&bytes, 2) && !has_ink_type(&bytes, 1));
    assert!(!targets(&bytes).iter().any(|t| t.contains("ink1.xml")));
    let mut again = read_docx(&bytes).unwrap();
    assert_eq!(images(&again)[0].media, new);
    // Deleted altogether.
    let Block::Paragraph(p) = &mut again.sections[0].blocks[0] else {
        panic!("paragraph")
    };
    for r in &mut p.runs {
        r.content.retain(|c| !matches!(c, RunContent::Image(_)));
    }
    let bytes = write_docx(&again).unwrap();
    assert!(part(&bytes, "word/ink/ink2.xml").is_none());
    assert!(!part(&bytes, "word/document.xml")
        .unwrap()
        .contains("contentPart"));
}

/// Markup as other applications write it: extra attributes, a picture as the fallback.
#[test]
fn ink_of_another_application_is_kept_as_it_is() {
    let (doc, _) = document(&[stroke(&[[0.0, 0.0], [100.0, 50.0]], false)]);
    let bytes = write_docx(&doc).unwrap();
    let ours = part(&bytes, "word/document.xml").unwrap();
    let theirs = ours.replace(
        "<w14:cNvContentPartPr/>",
        "<w14:cNvContentPartPr><a14:cpLocks xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" noRot=\"1\"/></w14:cNvContentPartPr>",
    );
    assert_ne!(ours, theirs);
    let mut pkg = Package::read(&bytes, &Limits::default()).unwrap();
    pkg.put_part("/word/document.xml", theirs.into_bytes());
    let file = pkg.write().unwrap();
    let mut back = read_docx(&file).unwrap();
    assert_eq!(images(&back).len(), 1);
    // Another paragraph changes; the ink stays as it was written.
    back.sections[0]
        .blocks
        .push(Block::Paragraph(Paragraph::new(
            bo_model::ParaProps::default(),
            vec![Run::text("More", RunProps::default())],
        )));
    let saved = part(&write_docx(&back).unwrap(), "word/document.xml").unwrap();
    assert!(saved.contains("noRot=\"1\""), "{saved}");
}

/// A canvas as other producers write it: a shape, a group and ink in a choice of its own.
fn foreign_canvas(bg: &str) -> Vec<u8> {
    let (doc, _) = document(&[stroke(&[[10.0, 10.0], [60.0, 30.0]], false)]);
    let mut pkg = Package::read(&write_docx(&doc).unwrap(), &Limits::default()).unwrap();
    let main = pkg.part("/word/document.xml").unwrap().data.clone();
    let main = String::from_utf8(main).unwrap();
    let rid = main
        .split("<w14:contentPart")
        .nth(1)
        .and_then(|x| x.split("r:id=\"").nth(1))
        .and_then(|x| x.split('"').next())
        .unwrap()
        .to_owned();
    let (from, to) = (
        main.find("<mc:AlternateContent").unwrap(),
        main.find("</mc:AlternateContent>").unwrap() + "</mc:AlternateContent>".len(),
    );
    let shape = |x: i64| {
        format!(
            "<wps:wsp><wps:cNvPr id=\"9\" name=\"S\"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"{x}\" y=\"100000\"/><a:ext cx=\"600000\" cy=\"400000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp>"
        )
    };
    let canvas = format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:wpc=\"http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas\" Requires=\"wpc\"><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"5486400\" cy=\"3200400\"/><wp:docPr id=\"4\" name=\"Canvas 4\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas\"><wpc:wpc xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><wpc:bg>{bg}</wpc:bg><wpc:whole><a:ln><a:noFill/></a:ln></wpc:whole>{}<wpg:wgp><wpg:cNvPr id=\"5\" name=\"G\"/><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"2000000\" y=\"1000000\"/><a:ext cx=\"1400000\" cy=\"600000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1400000\" cy=\"600000\"/></a:xfrm></wpg:grpSpPr>{}{}</wpg:wgp><mc:AlternateContent><mc:Choice xmlns:wpi=\"http://schemas.microsoft.com/office/word/2010/wordprocessingInk\" Requires=\"wpi\"><w14:contentPart xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{rid}\"><w14:nvContentPartPr><w14:cNvPr id=\"6\" name=\"Ink 6\"/><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm><a:off x=\"1000000\" y=\"2000000\"/><a:ext cx=\"660000\" cy=\"280000\"/></w14:xfrm></w14:contentPart></mc:Choice><mc:Fallback/></mc:AlternateContent></wpc:wpc></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent>",
        shape(100_000),
        shape(0),
        shape(800_000)
    );
    let main = format!("{}{canvas}{}", &main[..from], &main[to..]);
    pkg.put_part("/word/document.xml", main.into_bytes());
    pkg.write().unwrap()
}

// [MS-ODRAWXML] wordprocessingCanvas
#[test]
fn a_canvas_is_read_kept_and_written_at_the_size_it_is_shown_at() {
    let bytes = foreign_canvas("<a:noFill/>");
    let mut doc = read_docx(&bytes).unwrap();
    let img = images(&doc)[0].clone();
    let tree = doc.media.get(&img.media).unwrap().clone();
    assert!(bo_docx::is_canvas(&tree));
    let ink = bo_docx::canvas_ink(&tree);
    assert_eq!(ink.len(), 1);
    assert_eq!(ink[0].rect, [1_000_000, 2_000_000, 660_000, 280_000]);
    assert!(doc.media.contains_key(&ink[0].part));
    // Unchanged: as it was.
    let main = part(&bytes, "word/document.xml").unwrap();
    let same = part(&write_docx(&doc).unwrap(), "word/document.xml").unwrap();
    assert_eq!(main, same);

    // Half as wide: what is on it is written half as wide, the shapes of the group too.
    image_mut(&mut doc).width = Emu(2_743_200);
    let out = write_docx(&doc).unwrap();
    let main = part(&out, "word/document.xml").unwrap();
    assert!(main.contains("Requires=\"wpc\"") && main.contains("<wpg:wgp>"));
    assert!(!main.contains("<wpg:grpSp>"));
    assert!(main.contains("<v:group "));
    // Consumers that know canvases but no ink get the stroke as a freeform.
    assert!(main.contains("<mc:Fallback><wps:wsp>") && main.contains("<a:custGeom>"));
    assert!(has_ink_type(&out, 1));
    let again = read_docx(&out).unwrap();
    let img = images(&again)[0].clone();
    let tree = again.media.get(&img.media).unwrap();
    assert_eq!(bo_docx::canvas_space(tree), Some((2_743_200, 3_200_400)));
    assert_eq!(
        bo_docx::canvas_ink(tree)[0].rect,
        [500_000, 2_000_000, 330_000, 280_000]
    );
}

#[test]
fn a_canvas_with_a_background_is_kept_as_it_is() {
    let bytes = foreign_canvas("<a:solidFill><a:srgbClr val=\"FFEECC\"/></a:solidFill>");
    let doc = read_docx(&bytes).unwrap();
    assert!(images(&doc)
        .iter()
        .all(|i| !bo_model::diagram::is_group_name(&i.media)));
    let main = part(&bytes, "word/document.xml").unwrap();
    let same = write_docx(&doc).unwrap();
    assert_eq!(main, part(&same, "word/document.xml").unwrap());
    assert!(has_ink_type(&same, 1));
}
