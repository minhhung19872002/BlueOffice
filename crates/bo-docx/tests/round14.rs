//! BlueDoc round 14: Collapsed by default ([MS-DOCX] 2.6.1.1 w15:collapsed in pPr, the
//! reference writes it after outlineLvl) and the default tab stop interval (§17.15.1.25
//! defaultTabStop) patched into a read document's settings in CT_Settings order.
// Test helpers may unwrap: a panic is the desired failure mode here.
#![allow(clippy::unwrap_used)]

use bo_docx::{read_docx, write_docx, CT_DOCUMENT};
use bo_model::run_fx::TextEffects;
use bo_model::{Block, Document, ParaProps, Paragraph, Run, RunProps, Section, Twips};
use bo_opc::{Limits, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
}

fn first_props(doc: &Document) -> &ParaProps {
    match &doc.sections[0].blocks[0] {
        Block::Paragraph(p) => &p.props,
        _ => panic!("not a paragraph"),
    }
}

/// A document whose heading is collapsed by default and whose settings hold a 0.4" default
/// tab stop before the hyphenation settings (as the reference saves them).
fn sample() -> Vec<u8> {
    let mut p = Package::new();
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W}" xmlns:w15="{W15}"><w:body><w:p><w:pPr><w:outlineLvl w:val="0"/><w15:collapsed/></w:pPr><w:r><w:t>Head</w:t></w:r></w:p><w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    p.add_part("/word/document.xml", CT_DOCUMENT, doc.into_bytes())
        .unwrap();
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W}"><w:zoom w:percent="100"/><w:defaultTabStop w:val="576"/><w:autoHyphenation/><w:characterSpacingControl w:val="doNotCompress"/></w:settings>"#
    );
    p.add_part(
        "/word/settings.xml",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml",
        settings.into_bytes(),
    )
    .unwrap();
    p.set_relationships(
        "/word/document.xml",
        &[Relationship {
            id: "rId1".into(),
            rel_type:
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings"
                    .into(),
            target: "settings.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    p.set_relationships(
        "",
        &[Relationship {
            id: "rId1".into(),
            rel_type: REL_OFFICE_DOCUMENT.into(),
            target: "word/document.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    p.write().unwrap()
}

#[test]
fn reads_collapsed_and_default_tab_stop() {
    let doc = read_docx(&sample()).unwrap();
    assert_eq!(first_props(&doc).collapsed, Some(true));
    assert_eq!(doc.default_tab_stop, Some(Twips(576)));
}

#[test]
fn collapsed_written_after_outline_level_with_its_namespace() {
    let mut doc = Document::default();
    let props = ParaProps {
        outline_level: Some(1),
        collapsed: Some(true),
        ..ParaProps::default()
    };
    doc.sections = vec![Section {
        blocks: vec![Block::Paragraph(Paragraph::new(
            props,
            vec![Run::text("Mục", RunProps::default())],
        ))],
        ..Section::default()
    }];
    let bytes = write_docx(&doc).unwrap();
    // BO_ROUND14_OUT=<file.docx> keeps the output for OpenXmlValidator (bo-cli validate).
    if let Ok(out) = std::env::var("BO_ROUND14_OUT") {
        std::fs::write(out, &bytes).unwrap();
    }
    let main = part(&bytes, "/word/document.xml");
    let lvl = main.find("<w:outlineLvl").unwrap();
    let c = main.find("<w15:collapsed").unwrap();
    assert!(lvl < c, "{main}");
    assert!(main.contains(&format!(r#"<w15:collapsed xmlns:w15="{W15}"/>"#)));
    // The root declares w15 ignorable, as the reference's files (OpenXmlValidator: 0 errors).
    let root = &main[main.find("<w:document").unwrap()..];
    let root = &root[..root.find('>').unwrap()];
    assert!(root.contains(r#"mc:Ignorable="w15""#), "{root}");
    let back = read_docx(&bytes).unwrap();
    assert_eq!(first_props(&back).collapsed, Some(true));
}

/// w14 elements of a new document are declared ignorable at the root of their part (ECMA-376
/// Part 3, §10.2.1): OpenXmlValidator refused `w14:ligatures` in docDefaults without it.
#[test]
fn w14_elements_of_a_new_document_are_ignorable() {
    let fx = TextEffects {
        ligatures: Some("standardContextual".into()),
        ..TextEffects::default()
    };
    let props = RunProps {
        effects: Some(Box::new(fx)),
        ..RunProps::default()
    };
    let doc = Document {
        default_run: props.clone(),
        sections: vec![Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("fi", props)],
            ))],
            ..Section::default()
        }],
        ..Document::default()
    };
    let bytes = write_docx(&doc).unwrap();
    for (name, root) in [
        ("/word/document.xml", "<w:document"),
        ("/word/styles.xml", "<w:styles"),
    ] {
        let xml = part(&bytes, name);
        assert!(xml.contains("<w14:ligatures"), "{xml}");
        let tag = &xml[xml.find(root).unwrap()..];
        let tag = &tag[..tag.find('>').unwrap()];
        assert!(tag.contains(r#"mc:Ignorable="w14""#), "{tag}");
    }
}

/// Index and table entries (§17.16.5.72 XE …) are complex fields: as `w:fldSimple`, which earlier
/// versions wrote, they make the reference lose the text around them. Opening and saving such a
/// file repairs it, the kept paragraphs too.
#[test]
fn entry_fields_are_written_as_complex_fields() {
    let fld = |instr: &str, result: &str| {
        format!(
            r#"<w:fldSimple w:instr=" {instr} "><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">{result}</w:t></w:r></w:fldSimple>"#
        )
    };
    let empty = write_docx(&Document::default()).unwrap();
    let mut p = Package::read(&empty, &Limits::default()).unwrap();
    let para = format!(
        "<w:p><w:r><w:t>a</w:t></w:r>{}{}{}<w:r><w:t>b</w:t></w:r></w:p>",
        fld("XE &quot;x > y&quot;", ""),
        fld("PAGE", "1"),
        fld("TC &quot;t&quot; \\l 1", "r"),
    );
    let body = format!(
        r#"<w:document xmlns:w="{W}"><w:body>{para}<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{para}</w:tc></w:tr></w:tbl><w:p/></w:body></w:document>"#
    );
    p.put_part("/word/document.xml", body.into_bytes());
    let doc = read_docx(&p.write().unwrap()).unwrap();
    let bytes = write_docx(&doc).unwrap();
    // BO_FIELDS_OUT=<file.docx> keeps the output, to open it elsewhere.
    if let Ok(out) = std::env::var("BO_FIELDS_OUT") {
        std::fs::write(out, &bytes).unwrap();
    }
    let xml = part(&bytes, "/word/document.xml");
    assert_eq!(xml.matches("<w:fldSimple").count(), 2, "{xml}");
    assert_eq!(xml.matches(r#"w:instr=" PAGE ""#).count(), 2, "{xml}");
    let begin = r#"<w:r><w:rPr><w:b/></w:rPr><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:rPr><w:b/></w:rPr><w:instrText xml:space="preserve"> XE &quot;x > y&quot; </w:instrText></w:r><w:r><w:rPr><w:b/></w:rPr><w:fldChar w:fldCharType="end"/></w:r>"#;
    assert_eq!(xml.matches(begin).count(), 2, "{xml}");
    // A result that is there stays.
    assert_eq!(xml.matches(r#""separate""#).count(), 2, "{xml}");
    assert_eq!(xml.matches(r#""preserve">r</w:t>"#).count(), 2, "{xml}");
    // Written once, then stable.
    let again = write_docx(&read_docx(&bytes).unwrap()).unwrap();
    assert_eq!(part(&again, "/word/document.xml"), xml);
}

/// A package with text box, header, footer, notes and comments, each with `para` in it.
fn package_of_stories(para: &str) -> Vec<u8> {
    const WML: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let boxed = format!(
        r#"<w:p><w:r><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml" id="b1" style="width:200pt;height:60pt"><v:textbox><w:txbxContent>{para}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"#
    );
    let ns = format!(r#"xmlns:w="{W}" xmlns:r="{REL}""#);
    let note = |one: &str| {
        format!(
            r#"<w:{one}s {ns}><w:{one} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{one}><w:{one} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{one}><w:{one} w:id="1">{para}</w:{one}></w:{one}s>"#
        )
    };
    let stories = [
        ("header", "header1", format!("<w:hdr {ns}>{para}</w:hdr>")),
        ("footer", "footer1", format!("<w:ftr {ns}>{para}</w:ftr>")),
        ("footnotes", "footnotes", note("footnote")),
        ("endnotes", "endnotes", note("endnote")),
        (
            "comments",
            "comments",
            format!(
                r#"<w:comments {ns}><w:comment w:id="0" w:author="A">{para}</w:comment></w:comments>"#
            ),
        ),
    ];
    let body = format!(
        r#"<w:document {ns}><w:body>{para}{boxed}<w:p><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="1"/></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>c</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId1"/><w:footerReference w:type="default" r:id="rId2"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="850" w:bottom="1134" w:left="1701" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut p = Package::new();
    p.add_part("/word/document.xml", CT_DOCUMENT, body.into_bytes())
        .unwrap();
    let mut rels = Vec::new();
    for (i, (kind, name, xml)) in stories.into_iter().enumerate() {
        p.add_part(
            &format!("/word/{name}.xml"),
            &format!("{WML}.{kind}+xml"),
            xml.into_bytes(),
        )
        .unwrap();
        rels.push(Relationship {
            id: format!("rId{}", i + 1),
            rel_type: format!("{REL}/{kind}"),
            target: format!("{name}.xml"),
            mode: TargetMode::Internal,
        });
    }
    p.set_relationships("/word/document.xml", &rels);
    p.set_relationships(
        "/",
        &[Relationship {
            id: "rId1".into(),
            rel_type: REL_OFFICE_DOCUMENT.into(),
            target: "word/document.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    p.write().unwrap()
}

/// The repair reaches every story, and leaves a package with nothing to convert alone.
#[test]
fn entry_fields_are_repaired_in_every_story() {
    let para = |instr: &str| {
        format!(
            r#"<w:p><w:r><w:t>before</w:t></w:r><w:fldSimple w:instr=" {instr} "><w:r><w:t></w:t></w:r></w:fldSimple><w:r><w:t>after</w:t></w:r></w:p>"#
        )
    };
    let names = [
        "document",
        "header1",
        "footer1",
        "footnotes",
        "endnotes",
        "comments",
    ];
    let saved =
        write_docx(&read_docx(&package_of_stories(&para("XE &quot;x&quot;"))).unwrap()).unwrap();
    // BO_STORIES_OUT=<file.docx> keeps the output, to open it elsewhere.
    if let Ok(out) = std::env::var("BO_STORIES_OUT") {
        std::fs::write(out, &saved).unwrap();
    }
    for name in names {
        let xml = part(&saved, &format!("/word/{name}.xml"));
        let n = if name == "document" { 2 } else { 1 };
        assert!(!xml.contains("fldSimple"), "{name}: {xml}");
        assert_eq!(xml.matches("XE &quot;x&quot;").count(), n, "{name}: {xml}");
        assert_eq!(xml.matches("before").count(), n, "{name}: {xml}");
        assert_eq!(xml.matches("after").count(), n, "{name}: {xml}");
    }
    // No marker: every part is what it was, byte for byte.
    let plain = package_of_stories(&para("PAGE"));
    let kept = write_docx(&read_docx(&plain).unwrap()).unwrap();
    for name in names {
        let name = format!("/word/{name}.xml");
        assert_eq!(part(&kept, &name), part(&plain, &name), "{name}");
    }
}

/// Saving a signed file (ECMA-376 Part 2, §12) without an edit keeps every byte of its parts, so
/// the signature stays valid; an edited one is repaired.
#[test]
fn a_signed_file_is_repaired_only_when_edited() {
    let story = r#"<w:p><w:r><w:t>before</w:t></w:r><w:fldSimple w:instr=" XE &quot;x&quot; "/><w:r><w:t>after</w:t></w:r></w:p>"#;
    let mut p = Package::read(&package_of_stories(story), &Limits::default()).unwrap();
    p.add_part(
        "/_xmlsignatures/sig1.xml",
        "application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml",
        b"<Signature/>".to_vec(),
    )
    .unwrap();
    let signed = p.write().unwrap();
    let mut doc = read_docx(&signed).unwrap();
    let kept = write_docx(&doc).unwrap();
    let main = "/word/document.xml";
    assert_eq!(part(&kept, main), part(&signed, main));
    let new = vec![Run::text("new", RunProps::default())];
    let new = Block::Paragraph(Paragraph::new(ParaProps::default(), new));
    doc.sections[0].blocks.push(new);
    assert!(!part(&write_docx(&doc).unwrap(), main).contains("fldSimple"));
}

/// §17.15.1.78 CT_Settings is a sequence: a setting added to a file goes before `w:compat`.
#[test]
fn form_shading_is_added_before_compat() {
    let mut doc = read_docx(&write_docx(&Document::default()).unwrap()).unwrap();
    doc.design.do_not_shade_form_data = true;
    let settings = part(&write_docx(&doc).unwrap(), "/word/settings.xml");
    let at = settings.find("<w:doNotShadeFormData/>").unwrap();
    assert!(at < settings.find("<w:compat>").unwrap(), "{settings}");
}

#[test]
fn default_tab_stop_patched_before_hyphenation() {
    let mut doc = read_docx(&sample()).unwrap();
    doc.default_tab_stop = Some(Twips(851));
    let bytes = write_docx(&doc).unwrap();
    let settings = part(&bytes, "/word/settings.xml");
    assert_eq!(
        settings.matches("<w:defaultTabStop").count(),
        1,
        "{settings}"
    );
    let t = settings.find(r#"<w:defaultTabStop w:val="851"/>"#).unwrap();
    assert!(settings.find("<w:zoom").unwrap() < t);
    assert!(
        t < settings.find("<w:autoHyphenation/>").unwrap(),
        "{settings}"
    );
    assert_eq!(
        read_docx(&bytes).unwrap().default_tab_stop,
        Some(Twips(851))
    );
    // Back to the default: the element goes (absent = 720).
    doc.default_tab_stop = None;
    let settings = part(&write_docx(&doc).unwrap(), "/word/settings.xml");
    assert!(!settings.contains("<w:defaultTabStop"), "{settings}");
    // Collapsed kept on the unchanged heading.
    assert!(part(&write_docx(&doc).unwrap(), "/word/document.xml").contains("collapsed"));
}
