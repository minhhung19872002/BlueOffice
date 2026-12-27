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

/// Everything in the body goes on one line, so that an element is found with its neighbours.
fn edited_body(body: &str, edit: impl FnOnce(&mut Document)) -> String {
    let mut p = Package::new();
    let xml = format!(
        r#"<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
    );
    p.add_part("/word/document.xml", CT_DOCUMENT, xml.into_bytes())
        .unwrap();
    p.set_relationships(
        "",
        &[Relationship {
            id: "rId1".into(),
            rel_type: REL_OFFICE_DOCUMENT.into(),
            target: "word/document.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    let mut doc = read_docx(&p.write().unwrap()).unwrap();
    edit(&mut doc);
    part(&write_docx(&doc).unwrap(), "/word/document.xml")
}

/// §17.4.79 CT_Row: w:tblPrEx, then w:trPr, then the cells and what stands between them. An
/// edited table had all of it inside w:trPr.
#[test]
fn row_exceptions_and_bookmarks_stay_outside_the_row_properties() {
    let table = r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tblPrEx><w:jc w:val="center"/></w:tblPrEx><w:trPr><w:gridAfter w:val="1"/></w:trPr><w:bookmarkStart w:id="7" w:name="b"/><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:bookmarkEnd w:id="7"/></w:tr></w:tbl>"#;
    let xml = edited_body(table, |doc| {
        let Block::Table(t) = &mut doc.sections[0].blocks[0] else {
            panic!("not a table");
        };
        t.rows[0].props.header = true;
    });
    let row = &xml[xml.find("<w:tr>").unwrap()..xml.find("<w:tc>").unwrap()];
    let at = |s: &str| row.find(s).unwrap_or_else(|| panic!("no {s} in {row}"));
    assert!(row.starts_with("<w:tr><w:tblPrEx"), "{row}");
    assert!(at("</w:tblPrEx>") < at("<w:trPr>"), "{row}");
    assert!(at("<w:gridAfter") < at("</w:trPr>"), "{row}");
    assert!(at("</w:trPr>") < at("<w:bookmarkStart"), "{row}");
}

/// The marks of a paragraph mark are a sequence (EG_ParaRPrTrackChanges): ins, del, moveFrom,
/// moveTo. A moved paragraph whose mark was deleted later had moveTo first.
#[test]
fn a_deleted_mark_comes_before_its_move() {
    use bo_model::{RevMark, RevisionInfo};
    let xml = edited_body("<w:p><w:r><w:t>a</w:t></w:r></w:p>", |doc| {
        let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else {
            panic!("not a paragraph");
        };
        let mark = |id, moved| {
            Some(RevMark {
                info: RevisionInfo {
                    id,
                    author: "A".into(),
                    date: None,
                },
                moved,
            })
        };
        p.props.mark_ins = mark(1, true);
        p.props.mark_del = mark(2, false);
    });
    assert!(
        xml.find("<w:del ").unwrap() < xml.find("<w:moveTo ").unwrap(),
        "{xml}"
    );
}

/// §17.13.5: the id of a tracked change is its own. A pasted paragraph keeps the text of the
/// copied one verbatim, with its ids; the two forms of one text box repeat theirs on purpose.
#[test]
fn copied_tracked_changes_get_ids_of_their_own() {
    let boxed = r#"<w:p><w:r><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="wps"><w:t>x</w:t></mc:Choice><mc:Fallback><w:t><w:ins w:id="804"/></w:t></mc:Fallback></mc:AlternateContent></w:r></w:p>"#;
    let para = r#"<w:p><w:ins w:id="804" w:author="A"><w:r><w:t>new</w:t></w:r></w:ins></w:p>"#;
    let kept = edited_body(&format!("{boxed}{para}{para}"), |_| ());
    assert_eq!(kept.matches(r#"w:id="804""#).count(), 3, "as it was read");
    let xml = edited_body(&format!("{boxed}{para}"), |doc| {
        let copy = doc.sections[0].blocks[1].clone();
        doc.sections[0].blocks.push(copy);
    });
    assert_eq!(xml.matches("<w:t>new</w:t>").count(), 2, "{xml}");
    assert_eq!(xml.matches(r#"<w:ins w:id="804" w:author"#).count(), 1);
}

/// Unchanged paragraphs of an edited notes part keep names of the part's own namespaces
/// (w14:paraId); without the declarations the file cannot be opened. New links of notes are
/// relationships of the notes part (ECMA-376 Part 2, §9.3).
#[test]
fn edited_notes_keep_the_namespaces_and_get_their_own_links() {
    const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
    let story = "<w:p><w:r><w:t>note</w:t></w:r></w:p>";
    let mut p = Package::read(&package_of_stories(story), &Limits::default()).unwrap();
    let name = "/word/footnotes.xml";
    let xml = part(&p.write().unwrap(), name)
        .replacen(
            "<w:footnotes ",
            &format!(r#"<w:footnotes xmlns:w14="{W14}" "#),
            1,
        )
        .replace(
            "<w:p><w:r><w:t>note",
            r#"<w:p w14:paraId="4E411AE9"><w:r><w:t>note"#,
        );
    p.put_part(name, xml.into_bytes());
    let mut doc = read_docx(&p.write().unwrap()).unwrap();
    let props = RunProps {
        link: Some("https://example.com/".into()),
        ..RunProps::default()
    };
    let new = Paragraph::new(ParaProps::default(), vec![Run::text("link", props)]);
    let note = doc.footnotes.get_mut(&1).unwrap();
    note.push(Block::Paragraph(new));
    let bytes = write_docx(&doc).unwrap();
    let xml = part(&bytes, name);
    assert!(xml.contains("w14:paraId"), "{xml}");
    assert!(xml.contains("xmlns:w14="), "{xml}");
    let pkg = Package::read(&bytes, &Limits::default()).unwrap();
    let rels = pkg.relationships(name).unwrap();
    let link = rels
        .iter()
        .find(|r| r.target == "https://example.com/")
        .unwrap();
    assert!(xml.contains(&format!(r#"r:id="{}""#, link.id)), "{xml}");
}

/// §17.3.3.7 delText: also the texts of a phonetic guide (§17.3.3.25 ruby) in a deleted run; a
/// `w:t` there makes the document unreadable. A rejected deletion has `w:t` again.
#[test]
fn a_deleted_phonetic_guide_has_deleted_text() {
    let ruby = |tag: &str| {
        format!(
            r#"<w:ruby><w:rubyPr/><w:rt><w:r><{tag} xml:space="preserve">a</{tag}></w:r></w:rt><w:rubyBase><w:r><{tag}>b</{tag}></w:r></w:rubyBase></w:ruby>"#
        )
    };
    let run = |doc: &mut Document, del: bool| {
        let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else {
            panic!("a paragraph")
        };
        for r in &mut p.runs {
            r.props.del = del.then(bo_model::RevMark::default);
        }
    };
    let xml = edited_body(&format!("<w:p><w:r>{}</w:r></w:p>", ruby("w:t")), |d| {
        run(d, true);
    });
    assert!(xml.contains("<w:del "), "{xml}");
    assert!(xml.contains(&ruby("w:delText")), "{xml}");
    let del = format!(
        r#"<w:p><w:del w:id="1" w:author="A"><w:r>{}</w:r></w:del></w:p>"#,
        ruby("w:delText")
    );
    let xml = edited_body(&del, |d| run(d, false));
    assert!(xml.contains(&ruby("w:t")), "{xml}");
}

// ECMA-376 Part 1, §17.3.3.25 ruby: text and guides of equal formatting are one run of the model
// (after a paste, say); in the file each guide has its own run.
#[test]
fn each_phonetic_guide_has_its_own_run() {
    let ruby = r"<w:ruby><w:rubyPr/><w:rt><w:r><w:t>a</w:t></w:r></w:rt><w:rubyBase><w:r><w:t>b</w:t></w:r></w:rubyBase></w:ruby>";
    let xml = edited_body(
        &format!("<w:p><w:r>{ruby}</w:r><w:r>{ruby}</w:r></w:p>"),
        |d| {
            let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
                panic!("a paragraph")
            };
            let mut second = p.runs.remove(1).content;
            let first = &mut p.runs[0].content;
            first.push(bo_model::RunContent::Text("x".into()));
            first.append(&mut second);
        },
    );
    assert_eq!(
        xml.matches(&format!("<w:r>{ruby}</w:r>")).count(),
        2,
        "{xml}"
    );
}

// ECMA-376 Part 1, §17.3.3.7 delText: also in the branch of kept `mc:AlternateContent`.
#[test]
fn kept_content_in_a_deleted_run_has_deleted_text() {
    let alt = |t: &str| {
        format!(
            r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="w14"><w:{t}>[S]</w:{t}></mc:Choice></mc:AlternateContent>"#
        )
    };
    let xml = edited_body(&format!("<w:p><w:r>{}</w:r></w:p>", alt("t")), |d| {
        let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
            panic!("a paragraph")
        };
        p.runs[0].props.del = Some(bo_model::RevMark::default());
    });
    assert!(xml.contains("<w:delText>[S]</w:delText>"), "{xml}");
}

// The same for the text of a choice whose fallback is a picture.
#[test]
fn a_deleted_fallback_picture_has_deleted_text() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/doc/smartart-01-fallback-picture.docx");
    let mut d = read_docx(&std::fs::read(file).unwrap()).unwrap();
    for b in &mut d.sections[0].blocks {
        let Block::Paragraph(p) = b else { continue };
        for r in &mut p.runs {
            r.props.del = Some(bo_model::RevMark::default());
        }
    }
    let xml = part(&write_docx(&d).unwrap(), "/word/document.xml");
    assert!(xml.contains("<w:delText>[SmartArt]</w:delText>"), "{xml}");
}

// ECMA-376 Part 1, §17.5.2: a plain text, date, list, check box or bound control with an object, a
// link or a second paragraph is refused; it is written as a rich text control.
#[test]
fn plain_controls_with_rich_content_become_rich_text_controls() {
    let sdt = |pr: &str, content: &str| {
        format!(
            r#"<w:sdt><w:sdtPr><w:tag w:val="q"/>{pr}</w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"#
        )
    };
    let run = "<w:r><w:t>a</w:t></w:r>";
    let text = "<w:text/>";
    let link = |d: &mut Document| {
        let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
            panic!("a paragraph")
        };
        for r in &mut p.runs {
            r.props.link = Some("#x".into());
        }
    };
    let bold = |d: &mut Document| {
        let Block::Paragraph(p) = &mut d.sections[0].blocks[0] else {
            panic!("a paragraph")
        };
        for r in &mut p.runs {
            r.props.bold = Some(true);
        }
    };
    let inline = format!("<w:p>{}</w:p>", sdt(text, run));
    let block = sdt(text, &format!("<w:p>{run}</w:p>"));
    for body in [inline, block] {
        let xml = edited_body(&body, bold);
        assert!(xml.contains(text), "{xml}");
        let xml = edited_body(&body, link);
        assert!(
            !xml.contains(text) && xml.contains(r#"<w:tag w:val="q"/>"#),
            "{xml}"
        );
    }
    let xml = edited_body(&sdt(text, &format!("<w:p>{run}</w:p>")), |d| {
        let blocks = &mut d.sections[0].blocks;
        let Block::Paragraph(p) = &mut blocks[0] else {
            panic!("a paragraph")
        };
        let end = p.runs.pop().unwrap();
        blocks.insert(
            1,
            Block::Paragraph(Paragraph {
                runs: vec![end],
                ..Paragraph::default()
            }),
        );
    });
    assert!(!xml.contains(text), "{xml}");
}
