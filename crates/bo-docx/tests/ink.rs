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
        ..Run::text("", RunProps::default())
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
