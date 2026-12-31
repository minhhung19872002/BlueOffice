//! `bo_model::Document` → `.docx` (ECMA-376 Part 1, §17).
//!
//! Lossless strategy (ADR-0005): when the document came from a package, the
//! package is copied and only `document.xml` (plus styles/numbering/headers when
//! their model changed) is rewritten. Inside `document.xml`, every block whose
//! fingerprint matches its source is emitted verbatim; changed blocks are
//! regenerated, keeping unknown property children in schema order.

use crate::{plain_controls, story_end, Result, CT_DOCUMENT, CT_STYLES};
use bo_model::{
    fingerprint, Alignment, Block, Border, Borders, Cell, CellVAlign, ContentControl, ControlKind,
    Document, HeightRule, Image, Lang, LineSpacing, ParaProps, Paragraph, Raw, RevisionInfo, Run,
    RunContent, RunProps, Section, SectionBreak, StyleKind, TabAlign, TabLeader, Table, TableProps,
    TableWidth, VMerge, VertAlign, Wrap, WrapText,
};
use bo_opc::xml::escape;
use bo_opc::{Limits, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT, REL_STYLES};
use std::fmt::Write as _;

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WP14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
/// [MS-ODRAWXML] relationship to an HD Photo part (`a14:imgLayer` of an artistic effect).
const REL_HDPHOTO: &str = "http://schemas.microsoft.com/office/2007/relationships/hdphoto";
const REL_HYPERLINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL_HEADER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const REL_FOOTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";
const REL_NUMBERING: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_SETTINGS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const CT_NUMBERING: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
const CT_SETTINGS: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
const CT_HEADER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const CT_FOOTER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const REL_FOOTNOTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";
const REL_ENDNOTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes";
const CT_FOOTNOTES: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
const CT_ENDNOTES: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml";
const CT_COMMENTS: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
const CT_COMMENTS_EXT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml";
const CT_COMMENTS_IDS: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsIds+xml";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const M_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const W16CID_NS: &str = "http://schemas.microsoft.com/office/word/2016/wordml/cid";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

pub(crate) mod glossary;

/// Relationships of the main document part being written.
struct Rels {
    part: String,
    list: Vec<Relationship>,
    changed: bool,
}

impl Rels {
    fn id_for(&mut self, rel_type: &str, target: &str, external: bool) -> String {
        if let Some(r) = self.list.iter().find(|r| {
            r.rel_type == rel_type
                && (r.target == target
                    || (!external && bo_opc::resolve_target(&self.part, &r.target) == target))
        }) {
            return r.id.clone();
        }
        let mut n = self.list.len() + 1;
        while self.list.iter().any(|r| r.id == format!("rId{n}")) {
            n += 1;
        }
        let id = format!("rId{n}");
        self.list.push(Relationship {
            id: id.clone(),
            rel_type: rel_type.to_owned(),
            target: target.to_owned(),
            mode: if external {
                TargetMode::External
            } else {
                TargetMode::Internal
            },
        });
        self.changed = true;
        id
    }
}

struct Writer<'d> {
    doc: &'d Document,
    pkg: Package,
    rels: Rels,
    hf_counter: usize,
    drawing_id: u32,
    /// Writing endnote content (`NoteMark` becomes `w:endnoteRef`).
    in_endnote: bool,
    /// Inline content controls open in the paragraph being written.
    sdt_depth: usize,
    /// The inline content controls of that paragraph still to come ([`plain_controls::inline`]).
    sdt_rich: std::collections::VecDeque<Option<ContentControl>>,
    /// Form fields (§17.16.17) begun and not yet ended in the current paragraph.
    form_depth: usize,
    /// Parts of the new / edited SmartArt diagrams written so far, with the bytes to store
    /// (the data model naming its drawing relationship; CORE-SMART-005).
    diagram_parts: std::collections::BTreeMap<String, Vec<u8>>,
    /// Media parts written as pictures (a file diagram without its parts is one).
    picture_media: std::collections::BTreeSet<String>,
    /// Chart parts whose frames BlueOffice wrote (new / edited charts and moved file charts).
    chart_media: std::collections::BTreeSet<String>,
    /// Ink parts ([MS-ODRAWXML] §2.1.4) of the ink frames written anew: name → InkML.
    ink_parts: std::collections::BTreeMap<String, std::sync::Arc<Vec<u8>>>,
    /// The body is as it was read: closing paragraphs the reader added ([`story_end`]) stay out.
    as_read: bool,
}

/// Serialize a document to `.docx` bytes.
pub fn write_docx(doc: &Document) -> Result<Vec<u8>> {
    reset_ids();
    let (pkg, main) = match &doc.source {
        Some(src) => (
            Package::read(&src.bytes, &Limits::default())?,
            src.main_part.clone(),
        ),
        None => (Package::new(), "/word/document.xml".to_owned()),
    };
    let as_read = bo_opc::links::as_read(&pkg);
    let body = pkg.part(&main).map(|p| p.data.clone());
    let existing = pkg.relationships(&main)?;
    let mut w = Writer {
        doc,
        pkg,
        rels: Rels {
            part: main.clone(),
            list: existing,
            changed: false,
        },
        hf_counter: 0,
        drawing_id: 1000,
        in_endnote: false,
        sdt_depth: 0,
        sdt_rich: std::collections::VecDeque::new(),
        form_depth: 0,
        diagram_parts: std::collections::BTreeMap::new(),
        picture_media: std::collections::BTreeSet::new(),
        chart_media: std::collections::BTreeSet::new(),
        ink_parts: std::collections::BTreeMap::new(),
        as_read: false,
    };
    w.write_main(&main)?;
    let trimmed = without_unshown(doc, &w.pkg, &main, body.as_deref())?;
    let doc = trimmed.as_ref().unwrap_or(doc);
    w.doc = doc;
    w.write_styles(&main)?;
    w.write_numbering(&main)?;
    w.write_comments(&main)?;
    if let Some(src) = &doc.source {
        // Edited notes / header settings of a read document (§17.11, §17.15.1.35).
        if src.notes_fingerprint != notes_fingerprint(doc) {
            w.write_notes(&main)?;
        }
        if src.even_and_odd_headers != doc.even_and_odd_headers
            || src.display_background_shape != doc.design.display_background_shape
            || src.borders_do_not_surround
                != (
                    doc.design.borders_do_not_surround_header,
                    doc.design.borders_do_not_surround_footer,
                )
            || src.do_not_shade_form_data != doc.design.do_not_shade_form_data
            || src.math != doc.design.math
            || src.merge_kind != doc.design.merge_kind
            || src.protection != doc.protection
            || src.hyphenation != doc.hyphenation
            || src.track_revisions != doc.track_revisions
            || src.pages != doc.pages
            || src.default_tab_stop != doc.default_tab_stop
        {
            w.patch_settings(&main)?;
        }
    }
    w.write_theme(&main)?;
    if doc.source.is_none() {
        w.write_settings(&main)?;
        w.write_notes(&main)?;
        w.pkg.set_relationships(
            "/",
            &[Relationship {
                id: "rId1".into(),
                rel_type: REL_OFFICE_DOCUMENT.into(),
                target: main.trim_start_matches('/').to_owned(),
                mode: TargetMode::Internal,
            }],
        );
    }
    // §17.12 glossary document (building blocks), before the media it may refer to.
    w.write_glossary(&main)?;
    w.write_media()?;
    if crate::custom_xml::write_parts(&mut w.pkg, &main, &mut w.rels.list, doc)? {
        w.rels.changed = true;
    }
    w.write_keymap(&main)?;
    if w.rels.changed || doc.source.is_none() {
        let rels = w.rels.list.clone();
        w.pkg.set_relationships(&main, &rels);
    }
    // What was cut or deleted does not go along unseen.
    if body.is_some() && body.as_ref() != w.pkg.part(&main).map(|p| &p.data) {
        if bo_opc::links::has_preview(&w.pkg) {
            bo_opc::links::drop_preview(&mut w.pkg)?;
        }
        if titles_gone(&body.unwrap_or_default(), &w.pkg, &main) {
            bo_opc::links::drop_titles(&mut w.pkg);
        }
    }
    bo_opc::links::drop_unused(&as_read, &mut w.pkg)?;
    bo_opc::chart_style::complete(&mut w.pkg)?;
    let fixed: Vec<(String, String)> = (w.pkg.parts().iter())
        .filter(|p| p.name.starts_with("/word/") && p.name.ends_with(".xml"))
        .filter_map(|p| {
            let xml = std::str::from_utf8(&p.data).ok()?;
            Some((p.name.clone(), complex_marker_fields(xml)?))
        })
        .collect();
    let fixed = with_unique_ids(doc, &w.pkg, fixed)?;
    // Nothing else changed in a signed file: its signature stays valid.
    if fixed.is_empty() || !signed_as_read(doc, &w.pkg)? {
        for (name, xml) in fixed {
            w.pkg.put_part(&name, xml.into_bytes());
        }
    }
    Ok(w.pkg.write()?)
}

/// The ids (§17.11.14 footnoteReference `w:id` and alike) on the elements `name` of `xml`.
fn ids_on(xml: &[u8], name: &str) -> std::collections::BTreeSet<i32> {
    let xml = String::from_utf8_lossy(xml);
    let open = format!("<w:{name} ");
    (xml.split(open.as_str()).skip(1))
        .filter_map(|t| {
            let tag = t.split('>').next()?;
            let at = tag.find("w:id=")? + "w:id=".len() + 1;
            let value = tag.get(at..)?;
            value.split(['"', '\'']).next()?.trim().parse().ok()
        })
        .collect()
}

/// `doc` without the notes and comments whose place in the text was deleted; `None` when there
/// are none. `body` is the main part as it was read. Those without a place already then stay.
fn without_unshown(
    doc: &Document,
    pkg: &Package,
    main: &str,
    body: Option<&[u8]>,
) -> Result<Option<Document>> {
    if doc.footnotes.is_empty() && doc.endnotes.is_empty() && doc.comments.is_empty() {
        return Ok(None);
    }
    let now = pkg.part(main).map(|p| p.data.as_slice());
    if body.is_some() && body == now {
        return Ok(None);
    }
    let now = now.unwrap_or_default();
    let gone = |mark: &str, rel: &str, item: &str| -> Result<_> {
        let shown = ids_on(now, mark);
        let before = ids_on(body.unwrap_or_default(), mark);
        let part = pkg.related_part(main, rel)?.and_then(|n| pkg.part(&n));
        let kept = part.map(|p| ids_on(&p.data, item)).unwrap_or_default();
        Ok(move |id: i32| {
            (
                !shown.contains(&id) && before.contains(&id),
                !shown.contains(&id) && !kept.contains(&id),
            )
        })
    };
    let foot = gone("footnoteReference", REL_FOOTNOTES, "footnote")?;
    let end = gone("endnoteReference", REL_ENDNOTES, "endnote")?;
    let comment = gone("commentReference", crate::reader::REL_COMMENTS, "comment")?;
    let either = |(deleted, new): (bool, bool)| deleted || new;
    // A reply goes with what it answers; one without a mark of its own is no error.
    let mut lost: Vec<(i32, Option<&String>)> = Vec::new();
    for c in &doc.comments {
        let (deleted, new) = comment(c.id);
        let parent = c.parent_para_id.as_ref();
        let answered = parent.is_some() && lost.iter().any(|(_, p)| *p == parent);
        if deleted || answered || (new && parent.is_none()) {
            lost.push((c.id, c.para_id.as_ref()));
        }
    }
    let lost: Vec<i32> = lost.into_iter().map(|(id, _)| id).collect();
    let mut out = None;
    if doc.footnotes.keys().any(|i| either(foot(*i)))
        || doc.endnotes.keys().any(|i| either(end(*i)))
        || !lost.is_empty()
    {
        let mut d = doc.clone();
        d.footnotes.retain(|i, _| !either(foot(*i)));
        d.endnotes.retain(|i, _| !either(end(*i)));
        d.comments.retain(|c| !lost.contains(&c.id));
        out = Some(d);
    }
    Ok(out)
}

/// Whether the extended properties list a title that stood in the text (`before`) and is gone.
fn titles_gone(before: &[u8], pkg: &Package, main: &str) -> bool {
    let words = |xml: &str| {
        let mut out = String::new();
        for piece in xml.split('<') {
            out.push_str(piece.split_once('>').map_or("", |(_, t)| t));
        }
        out
    };
    let Some(titles) = bo_opc::links::titles(pkg) else {
        return false;
    };
    let now = (pkg.part(main)).map(|p| words(&String::from_utf8_lossy(&p.data)));
    let before = words(&String::from_utf8_lossy(before));
    titles
        .split('<')
        .filter_map(|t| Some(t.split_once('>')?.1.trim()))
        .any(|t| {
            !t.is_empty() && before.contains(t) && !now.as_ref().is_some_and(|n| n.contains(t))
        })
}

/// `fixed` (parts to write differently, by name) with the repeated ids of the parts that are
/// not as they were read made unique ([`unique_part_ids`]).
fn with_unique_ids(
    doc: &Document,
    pkg: &Package,
    mut fixed: Vec<(String, String)>,
) -> Result<Vec<(String, String)>> {
    let mut read = None;
    for p in pkg.parts() {
        if !(p.name.starts_with("/word/") && p.name.ends_with(".xml")) {
            continue;
        }
        let at = fixed.iter().position(|(name, _)| *name == p.name);
        let xml = match at {
            Some(i) => fixed[i].1.as_str(),
            None => std::str::from_utf8(&p.data).unwrap_or_default(),
        };
        let ids = unique_part_ids(xml);
        let shapes = crate::shape_ids::unique(ids.as_deref().unwrap_or(xml));
        let Some(xml) = shapes.or(ids) else {
            continue;
        };
        if let Some(src) = &doc.source {
            if read.is_none() {
                read = Some(Package::read(&src.bytes, &Limits::default())?);
            }
            let as_read = |r: &Package| r.part(&p.name).is_some_and(|q| q.data == p.data);
            if read.as_ref().is_some_and(as_read) {
                continue;
            }
        }
        match at {
            Some(i) => fixed[i].1 = xml,
            None => fixed.push((p.name.clone(), xml)),
        }
    }
    Ok(fixed)
}

/// `pkg` has a digital signature (ECMA-376 Part 2, §12.2.1) and the parts `doc` was read from.
fn signed_as_read(doc: &Document, pkg: &Package) -> Result<bool> {
    let signed = |p: &bo_opc::Part| p.name.starts_with("/_xmlsignatures/");
    let Some(src) = doc
        .source
        .as_ref()
        .filter(|_| pkg.parts().iter().any(signed))
    else {
        return Ok(false);
    };
    let read = Package::read(&src.bytes, &Limits::default())?;
    Ok(read.parts().len() == pkg.parts().len()
        && (read.parts().iter()).all(|p| pkg.part(&p.name).is_some_and(|q| q.data == p.data)))
}

/// `o:signatureline` (ECMA-376 Part 4, §19.2.2.30; `CT_SignatureLine`): the
/// `suggestedsigner*` attributes are namespace-qualified, the others are not.
fn signature_line_xml(l: &bo_model::SignatureLine) -> String {
    let tf = |b: bool| if b { "t" } else { "f" };
    let mut x = format!(
        "<o:signatureline v:ext=\"edit\" id=\"{}\" provid=\"{}\"",
        escape(&l.id),
        escape(if l.provider_id.is_empty() {
            "{00000000-0000-0000-0000-000000000000}"
        } else {
            &l.provider_id
        })
    );
    for (name, v) in [
        ("o:suggestedsigner", &l.suggested_signer),
        ("o:suggestedsigner2", &l.suggested_signer2),
        ("o:suggestedsigneremail", &l.suggested_signer_email),
    ] {
        if !v.is_empty() {
            let _ = write!(x, " {name}=\"{}\"", escape(v));
        }
    }
    if !l.signing_instructions.is_empty() {
        let _ = write!(
            x,
            " signinginstructionsset=\"t\" signinginstructions=\"{}\"",
            escape(&l.signing_instructions)
        );
    }
    if l.allow_comments {
        x.push_str(" allowcomments=\"t\"");
    }
    if !l.show_sign_date {
        x.push_str(" showsigndate=\"f\"");
    }
    let _ = write!(x, " issignatureline=\"{}\"/>", tf(l.is_signature_line));
    x
}

/// Fingerprint of the footnotes and endnotes (detects edited notes).
pub(crate) fn notes_fingerprint(doc: &Document) -> u64 {
    fingerprint(&(&doc.footnotes, &doc.endnotes))
}

/// The `CT_Settings` children (§17.15.1.78) following displayBackgroundShape, in order.
const SETTINGS_AFTER_BG: &[&str] = &[
    "printPostScriptOverText",
    "printFractionalCharacterWidth",
    "printFormsData",
    "embedTrueTypeFonts",
    "embedSystemFonts",
    "saveSubsetFonts",
    "saveFormsData",
    "mirrorMargins",
    "alignBordersAndEdges",
    "bordersDoNotSurroundHeader",
    "bordersDoNotSurroundFooter",
    "gutterAtTop",
    "hideSpellingErrors",
    "hideGrammaticalErrors",
    "activeWritingStyle",
    "proofState",
    "formsDesign",
    "attachedTemplate",
    "linkStyles",
    "stylePaneFormatFilter",
    "stylePaneSortMethod",
    "documentType",
    "mailMerge",
    "revisionView",
    "trackRevisions",
    "doNotTrackMoves",
    "doNotTrackFormatting",
    "documentProtection",
    "autoFormatOverride",
    "styleLockTheme",
    "styleLockQFSet",
    "defaultTabStop",
    "autoHyphenation",
    "consecutiveHyphenLimit",
    "hyphenationZone",
    "doNotHyphenateCaps",
    "showEnvelope",
    "summaryLength",
    "clickAndTypeStyle",
    "defaultTableStyle",
    "evenAndOddHeaders",
    "bookFoldRevPrinting",
    "bookFoldPrinting",
    "characterSpacingControl",
    "compat",
    "rsids",
    "themeFontLang",
    "clrSchemeMapping",
    "shapeDefaults",
    "decimalSymbol",
    "listSeparator",
];

/// Whether `instr` is a field that marks a place and shows nothing (ECMA-376 Part 1, §17.16.5.72
/// XE, §17.16.5.62 TA, §17.16.5.69 TC, RD and PRIVATE).
fn is_marker_field(instr: &str) -> bool {
    let kind = instr.split_whitespace().next().unwrap_or_default();
    ["XE", "TA", "TC", "RD", "PRIVATE"]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k))
}

/// `xml` with every marker field written as `w:fldSimple` (§17.16.19) turned into a complex field
/// (§17.16.18 fldChar), or `None` when it has none. The reference drops text before a simple one
/// and takes the text after it for field code (observed); files saved by earlier versions have
/// them, also in paragraphs that are kept as they were.
fn complex_marker_fields(xml: &str) -> Option<String> {
    const CLOSE: &str = "</w:fldSimple>";
    let mut out = String::new();
    let mut from = 0;
    let mut kept = 0;
    while let Some(at) = find_element(&xml[from..], "w:fldSimple").map(|i| from + i) {
        // A `>` may stand in an attribute value.
        let mut quote = None;
        let end = xml[at..].find(|c| match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                false
            }
            (Some(q), c) if c == q => {
                quote = None;
                false
            }
            (q, c) => q.is_none() && c == '>',
        });
        let Some(end) = end.map(|i| at + i) else {
            break;
        };
        let tag = &xml[at..end];
        let (inner, next) = if tag.ends_with('/') {
            ("", end + 1)
        } else if let Some(i) = xml[end..].find(CLOSE) {
            (&xml[end + 1..end + i], end + i + CLOSE.len())
        } else {
            break;
        };
        from = end + 1;
        let instr = tag
            .split_once(" w:instr=\"")
            .and_then(|(_, v)| v.split_once('"'))
            .map_or("", |(v, _)| v);
        if !is_marker_field(instr) || inner.contains("<w:fldSimple") {
            continue;
        }
        let rpr = inner
            .strip_prefix("<w:r><w:rPr>")
            .and_then(|r| r.split_once("</w:rPr>"))
            .filter(|(p, _)| !p.contains("<w:rPrChange"))
            .map_or(String::new(), |(p, _)| format!("<w:rPr>{p}</w:rPr>"));
        let lock = if tag.contains(" w:fldLock=\"1\"") {
            " w:fldLock=\"1\""
        } else {
            ""
        };
        out.push_str(&xml[kept..at]);
        let _ = write!(
            out,
            "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"{lock}/></w:r><w:r>{rpr}<w:instrText xml:space=\"preserve\">{instr}</w:instrText></w:r>"
        );
        // A marker has no result, so no separator either.
        if inner
            .split('<')
            .any(|t| t.split_once('>').is_some_and(|(_, text)| !text.is_empty()))
        {
            let _ = write!(
                out,
                "<w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r>{inner}"
            );
        }
        let _ = write!(out, "<w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>");
        kept = next;
        from = next;
    }
    if kept == 0 {
        return None;
    }
    out.push_str(&xml[kept..]);
    Some(out)
}

/// The settings following `name` in [`SETTINGS_AFTER_BG`].
/// The CT_Settings children after `name` of [`SETTINGS_AFTER_EVEN_ODD`].
fn settings_after_even_odd(name: &str) -> &'static [&'static str] {
    SETTINGS_AFTER_EVEN_ODD
        .iter()
        .position(|n| *n == name)
        .map_or(&[], |i| &SETTINGS_AFTER_EVEN_ODD[i + 1..])
}

fn settings_after(name: &str) -> &'static [&'static str] {
    SETTINGS_AFTER_BG
        .iter()
        .position(|n| *n == name)
        .map_or(&[], |i| &SETTINGS_AFTER_BG[i + 1..])
}

/// `xml` (a settings part) with `el` inserted before the first of `after` present, else
/// at the end.
fn insert_setting(xml: &str, el: &str, after: &[&str]) -> String {
    let at = after
        .iter()
        .filter_map(|n| find_element(xml, &format!("w:{n}")))
        .min()
        .or_else(|| xml.rfind("</w:settings>"));
    let mut s = xml.to_owned();
    if let Some(at) = at {
        s.insert_str(at, el);
    }
    s
}

/// `xml` (a settings part) with `names` as the special notes in its §17.11.11 footnotePr /
/// §17.11.4 endnotePr, after the properties of the numbers there.
fn with_special_notes(xml: &str, item: &str, names: &str) -> String {
    let tag = format!("{item}Pr");
    let mut props = String::new();
    let mut s = xml.to_owned();
    if let Some(at) = find_element(xml, &format!("w:{tag}")) {
        let close = format!("</w:{tag}>");
        let inside = xml[at..].find('>').map(|gt| at + gt + 1);
        if let Some(from) = inside.filter(|e| !xml[..*e].ends_with("/>")) {
            if let Some(len) = xml[from..].find(&close) {
                props = remove_empty_element(&xml[from..from + len], &format!("w:{item}"));
            }
        }
        s = remove_empty_element(&s, &format!("w:{tag}"));
    }
    insert_setting(
        &s,
        &format!("<w:{tag}>{props}{names}</w:{tag}>"),
        settings_after_even_odd(&tag),
    )
}

/// When `content` holds w14 or w15 elements ([MS-DOCX] 2.6.1.1 collapsed, 2.6.1.18 ligatures …),
/// the root start tag `root` of `xml` declares their namespaces as ignorable (ECMA-376 Part 3,
/// §10.2.1 mc:Ignorable), as the reference writes them, so older consumers skip them. The same for
/// attributes (`w14:paraId`), and the namespace of equations (ECMA-376 Part 1, §22.1) is declared.
fn ignorable_ext(xml: &str, root: &str, content: &str) -> String {
    let mut out = xml.to_owned();
    for (prefix, ns) in [("w14", W14_NS), ("w15", W15_NS)] {
        if content.contains(&format!("<{prefix}:")) || content.contains(&format!(" {prefix}:")) {
            out = ignorable(&out, root, prefix, ns);
        }
    }
    if content.contains("<m:") {
        if let Some(at) = find_element(&out, root) {
            let end = out[at..].find('>').map_or(out.len(), |e| at + e);
            if !out[at..end].contains("xmlns:m=") {
                let ns = format!(" xmlns:m=\"{M_NS}\"");
                out.insert_str(at + 1 + root.len(), &ns);
            }
        }
    }
    out
}

fn ignorable(xml: &str, root: &str, prefix: &str, ns: &str) -> String {
    let Some(at) = find_element(xml, root) else {
        return xml.to_owned();
    };
    let Some(end) = xml[at..].find('>').map(|e| at + e) else {
        return xml.to_owned();
    };
    let tag = &xml[at..end];
    let mut add = String::new();
    if !tag.contains(&format!("xmlns:{prefix}=")) {
        let _ = write!(add, " xmlns:{prefix}=\"{ns}\"");
    }
    if !tag.contains("xmlns:mc=") {
        let _ = write!(add, " xmlns:mc=\"{MC_NS}\"");
    }
    let mut tag = tag.to_owned();
    if let Some(i) = tag.find("mc:Ignorable=\"") {
        let v = i + "mc:Ignorable=\"".len();
        let close = tag[v..].find('"').map_or(tag.len(), |c| v + c);
        if !tag[v..close].split_whitespace().any(|p| p == prefix) {
            tag.insert_str(close, &format!(" {prefix}"));
        }
    } else {
        let _ = write!(add, " mc:Ignorable=\"{prefix}\"");
    }
    let self_closing = tag.ends_with('/');
    if self_closing {
        tag.pop();
    }
    tag.push_str(&add);
    if self_closing {
        tag.push('/');
    }
    format!("{}{tag}{}", &xml[..at], &xml[end..])
}

/// Byte offset of the first `<tag` start (followed by `/`, `>` or whitespace).
fn find_element(xml: &str, tag: &str) -> Option<usize> {
    let pat = format!("<{tag}");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&pat) {
        let at = from + i;
        let next = xml[at + pat.len()..].chars().next();
        if next.is_some_and(|c| c == '/' || c == '>' || c.is_whitespace()) {
            return Some(at);
        }
        from = at + pat.len();
    }
    None
}

/// Remove every empty element `<tag …/>` (or `<tag …></tag>`).
/// CT_Settings children that follow the hyphenation settings (§17.15.1.78).
const AFTER_HYPHENATION: &[&str] = &[
    "showEnvelope",
    "summaryLength",
    "clickAndTypeStyle",
    "defaultTableStyle",
    "evenAndOddHeaders",
    "bookFoldRevPrinting",
    "bookFoldPrinting",
    "bookFoldPrintingSheets",
    "drawingGridHorizontalSpacing",
    "drawingGridVerticalSpacing",
    "displayHorizontalDrawingGridEvery",
    "displayVerticalDrawingGridEvery",
    "doNotUseMarginsForDrawingGridOrigin",
    "drawingGridHorizontalOrigin",
    "drawingGridVerticalOrigin",
    "doNotShadeFormData",
    "noPunctuationKerning",
    "characterSpacingControl",
    "printTwoOnOne",
    "strictFirstAndLastChars",
    "noLineBreaksAfter",
    "noLineBreaksBefore",
    "savePreviewPicture",
    "updateFields",
    "hdrShapeDefaults",
    "footnotePr",
    "endnotePr",
    "compat",
    "docVars",
    "rsids",
    "mathPr",
    "attachedSchema",
    "themeFontLang",
    "clrSchemeMapping",
    "doNotIncludeSubdocsInStats",
    "doNotAutoCompressPictures",
    "forceUpgrade",
    "captions",
    "readModeInkLockDown",
    "smartTagType",
    "schemaLibrary",
    "shapeDefaults",
    "doNotEmbedSmartTags",
    "decimalSymbol",
    "listSeparator",
];

/// `w:mailMerge` (§17.14.20) of a main document that names no data source: the recipients are
/// chosen when the merge is done.
fn merge_xml(kind: bo_model::MergeKind) -> String {
    format!(
        "<w:mailMerge><w:mainDocumentType w:val=\"{}\"/><w:dataType w:val=\"textFile\"/></w:mailMerge>",
        kind.xml()
    )
}

/// Settings `s` with the main document type `kind`; `None` ends the merge (§17.14.20).
fn with_merge_kind(s: &str, kind: Option<bo_model::MergeKind>) -> String {
    const TYPE: &str = "<w:mainDocumentType w:val=\"";
    if let (Some(k), Some(at)) = (kind, s.find(TYPE)) {
        let from = at + TYPE.len();
        if let Some(len) = s[from..].find('"') {
            return format!("{}{}{}", &s[..from], k.xml(), &s[from + len..]);
        }
    }
    let s = remove_empty_element(s, "w:mailMerge");
    match kind {
        Some(k) => insert_setting(&s, &merge_xml(k), settings_after("mailMerge")),
        None => s,
    }
}

/// Hyphenation settings in CT_Settings order: §17.15.1.10 autoHyphenation,
/// §17.15.1.21 consecutiveHyphenLimit, §17.15.1.52 hyphenationZone, §17.15.1.40
/// doNotHyphenateCaps (defaults omitted).
fn hyphenation_xml(h: &bo_model::Hyphenation) -> String {
    let mut s = String::new();
    if h.auto {
        s.push_str("<w:autoHyphenation/>");
    }
    if let Some(n) = h.consecutive_limit.filter(|n| *n > 0) {
        let _ = write!(s, "<w:consecutiveHyphenLimit w:val=\"{n}\"/>");
    }
    if let Some(z) = h.zone {
        let _ = write!(s, "<w:hyphenationZone w:val=\"{}\"/>", z.0.max(0));
    }
    if h.no_caps {
        s.push_str("<w:doNotHyphenateCaps/>");
    }
    s
}

/// A file path as a URI for an external relationship target (`file:///C:/a/b.xlsx`);
/// URIs are kept.
fn file_uri(path: &str) -> String {
    if path.contains("://") {
        return path.to_owned();
    }
    let p = path.replace('\\', "/").replace(' ', "%20");
    if p.starts_with('/') {
        format!("file://{p}")
    } else if p.as_bytes().get(1) == Some(&b':') {
        format!("file:///{p}")
    } else {
        p
    }
}

/// §22.1.2.62 mathPr, its children in schema order (CT_MathPr).
fn math_settings_xml(m: &bo_model::MathSettings) -> String {
    let on = |v: bool| if v { "" } else { " m:val=\"0\"" };
    let wrap = if m.wrap_right {
        "<m:wrapRight/>".to_owned()
    } else {
        format!("<m:wrapIndent m:val=\"{}\"/>", m.wrap_indent.0)
    };
    format!(
        "<m:mathPr xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:mathFont m:val=\"{}\"/><m:brkBin m:val=\"{}\"/><m:brkBinSub m:val=\"{}\"/><m:smallFrac{}/><m:dispDef{}/><m:lMargin m:val=\"{}\"/><m:rMargin m:val=\"{}\"/><m:defJc m:val=\"{}\"/>{wrap}<m:intLim m:val=\"{}\"/><m:naryLim m:val=\"{}\"/></m:mathPr>",
        escape(&m.font),
        escape(&m.break_bin),
        escape(&m.break_bin_sub),
        on(m.small_frac),
        on(m.display_defaults),
        m.left_margin.0,
        m.right_margin.0,
        escape(&m.justify),
        escape(&m.int_limits),
        escape(&m.nary_limits),
    )
}

fn remove_empty_element(xml: &str, tag: &str) -> String {
    let mut s = xml.to_owned();
    while let Some(at) = find_element(&s, tag) {
        let Some(gt) = s[at..].find('>') else { break };
        let mut end = at + gt + 1;
        if !s[..end].ends_with("/>") {
            let close = format!("</{tag}>");
            match s[end..].find(&close) {
                Some(c) => end += c + close.len(),
                None => break,
            }
        }
        s.replace_range(at..end, "");
    }
    s
}

/// The texts of kept run content, as a phonetic guide (§17.3.3.25 ruby), in a deleted run are `w:delText`
/// (§17.3.3.7) too, and `w:t` again when the deletion is rejected: with `w:t` inside `w:del`
/// the document is refused.
fn deleted_text(xml: &str, deleted: bool) -> String {
    let (from, to) = if deleted {
        ("w:t", "w:delText")
    } else {
        ("w:delText", "w:t")
    };
    let mut out = xml.to_owned();
    for (open, end) in [("<", ">"), ("<", " "), ("</", ">")] {
        out = out.replace(&format!("{open}{from}{end}"), &format!("{open}{to}{end}"));
    }
    out
}

impl Writer<'_> {
    fn write_main(&mut self, main: &str) -> Result<()> {
        let (prefix, suffix) = match &self.doc.source {
            Some(s) if !s.body_prefix.is_empty() => (s.body_prefix.clone(), s.body_suffix.clone()),
            _ => (
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"{WP_NS}\" xmlns:a=\"{A_NS}\" xmlns:pic=\"{PIC_NS}\"><w:body>"
                ),
                "</w:body></w:document>".to_owned(),
            ),
        };
        self.as_read = self.body_as_read(main, &prefix, &suffix);
        let mut body = String::new();
        let mut cc_depth = 0;
        let n = self.doc.sections.len();
        for (si, sec) in self.doc.sections.iter().enumerate() {
            let last = si + 1 == n;
            let sect_unchanged = sec
                .src
                .as_ref()
                .is_some_and(|r| r.fingerprint == sec.props_fingerprint());
            let count = sec.blocks.len();
            for (bi, b) in sec.blocks.iter().enumerate() {
                let carries_sect = !last && bi + 1 == count;
                // §17.5.2.29 block-level sdt around paragraphs.
                open_block_controls(&mut body, &sec.blocks[bi..], &mut cc_depth);
                match b {
                    Block::Paragraph(p) if carries_sect => {
                        // The paragraph mark holds this section's sectPr (§17.6.17).
                        let para_unchanged = p
                            .src
                            .as_ref()
                            .is_some_and(|r| r.fingerprint == p.content_fingerprint())
                            && !story_end::is_added(p);
                        if para_unchanged && sect_unchanged {
                            body.push_str(
                                &p.src
                                    .as_ref()
                                    .map(|r| r.xml.to_string())
                                    .unwrap_or_default(),
                            );
                        } else {
                            let sp = self.sect_pr(sec)?;
                            body.push_str(&self.paragraph(p, Some(&sp)));
                        }
                    }
                    _ => {
                        let xml = self.block(b);
                        body.push_str(&xml);
                        if carries_sect {
                            let sp = self.sect_pr(sec)?;
                            body.push_str(&format!("<w:p><w:pPr>{sp}</w:pPr></w:p>"));
                        }
                    }
                }
                close_block_controls(&mut body, b, &mut cc_depth);
            }
            close_all_block_controls(&mut body, &mut cc_depth);
            if last {
                let sp = self.sect_pr(sec)?;
                body.push_str(&sp);
            }
        }
        self.as_read = false;
        let bg = self.doc.design.background;
        let fill = self.doc.design.background_fill.as_ref();
        let prefix = match &self.doc.source {
            Some(s)
                if s.background == bg
                    && s.background_theme == self.doc.design.background_theme
                    && s.background_fill.as_ref() == fill =>
            {
                prefix
            }
            _ => match fill {
                // Fill effect: a VML background (ECMA-376 Part 4, §19.1.2.2, §19.1.2.5).
                Some(f) => {
                    let rid = f
                        .image
                        .as_deref()
                        .filter(|p| self.doc.media.contains_key(*p))
                        .map(|p| self.rels.id_for(REL_IMAGE, p, false));
                    let mut s = remove_empty_element(&prefix, "w:background");
                    if let Some(at) = find_element(&s, "w:body") {
                        let c = bg.unwrap_or(bo_model::Color::WHITE);
                        s.insert_str(at, &crate::page_fill::write(c, f, rid.as_deref()));
                    }
                    s
                }
                None => with_background(&prefix, bg, self.doc.design.background_theme.as_ref()),
            },
        };
        let prefix = ignorable_ext(&prefix, "w:document", &body);
        let xml = format!("{prefix}{body}{suffix}");
        if self.doc.source.is_some() {
            self.pkg.put_part(main, xml.into_bytes());
        } else {
            self.pkg.add_part(main, CT_DOCUMENT, xml.into_bytes())?;
        }
        Ok(())
    }

    /// The body has closing paragraphs of the reader and is otherwise what the file has.
    fn body_as_read(&self, main: &str, prefix: &str, suffix: &str) -> bool {
        let sections = &self.doc.sections;
        if !sections.iter().any(|s| story_end::any_added(&s.blocks)) {
            return false;
        }
        let mut xml = prefix.to_owned();
        let mut depth = 0;
        for (i, sec) in sections.iter().enumerate() {
            for (k, b) in sec.blocks.iter().enumerate() {
                open_block_controls(&mut xml, &sec.blocks[k..], &mut depth);
                match b {
                    Block::Paragraph(p) => match &p.src {
                        Some(r) if r.fingerprint == p.content_fingerprint() => xml.push_str(&r.xml),
                        _ => return false,
                    },
                    Block::Table(t) => match &t.src {
                        Some(r) if r.fingerprint == t.content_fingerprint() => xml.push_str(&r.xml),
                        _ => return false,
                    },
                    Block::Opaque(r) => xml.push_str(&r.xml),
                }
                close_block_controls(&mut xml, b, &mut depth);
            }
            close_all_block_controls(&mut xml, &mut depth);
            match &sec.src {
                Some(r) if r.fingerprint == sec.props_fingerprint() => {
                    // Those of the other sections are in their last paragraph.
                    if i + 1 == sections.len() {
                        xml.push_str(&r.xml);
                    }
                }
                Some(_) => return false,
                // A body without section properties.
                None => {}
            }
        }
        xml.push_str(suffix);
        (self.pkg.part(main))
            .and_then(|p| std::str::from_utf8(&p.data).ok())
            .is_some_and(|read| story_end::same_markup(&xml, read))
    }

    fn block(&mut self, b: &Block) -> String {
        match b {
            Block::Paragraph(p) if story_end::is_added(p) => {
                if self.as_read {
                    String::new()
                } else {
                    self.paragraph(p, None)
                }
            }
            // A cell of it ends with a table: word processors refuse the file as it was.
            Block::Table(t)
                if !self.as_read
                    && (t.rows.iter().flat_map(|r| &r.cells))
                        .any(|c| story_end::any_added(&c.blocks)) =>
            {
                self.table(t)
            }
            Block::Paragraph(p) => match &p.src {
                Some(r) if r.fingerprint == p.content_fingerprint() => r.xml.to_string(),
                _ => self.paragraph(p, None),
            },
            Block::Table(t) => match &t.src {
                Some(r) if r.fingerprint == t.content_fingerprint() => r.xml.to_string(),
                _ => self.table(t),
            },
            Block::Opaque(r) => r.xml.to_string(),
        }
    }

    fn blocks(&mut self, blocks: &[Block]) -> String {
        let mut s = String::new();
        let mut depth = 0;
        for (i, b) in blocks.iter().enumerate() {
            open_block_controls(&mut s, &blocks[i..], &mut depth);
            s.push_str(&self.block(b));
            close_block_controls(&mut s, b, &mut depth);
        }
        close_all_block_controls(&mut s, &mut depth);
        s
    }

    // ------------------------------------------------------------ paragraph

    fn paragraph(&mut self, p: &Paragraph, sect_pr: Option<&str>) -> String {
        let outer_sdt = std::mem::take(&mut self.sdt_depth);
        let outer_rich = std::mem::replace(&mut self.sdt_rich, plain_controls::inline(&p.runs));
        let outer_form = std::mem::take(&mut self.form_depth);
        let mut s = String::from("<w:p>");
        let mut props = ppr_children(&p.props);
        if let Some(sp) = sect_pr {
            props.push(("sectPr".into(), sp.to_owned()));
        }
        let ppr = ordered(PPR_ORDER, props);
        if !ppr.is_empty() {
            let _ = write!(s, "<w:pPr>{ppr}</w:pPr>");
        }
        let mut i = 0;
        while i < p.runs.len() {
            let run = &p.runs[i];
            if let Some(link) = &run.props.link {
                // Group consecutive runs with the same link into one w:hyperlink (§17.16.22).
                let mut j = i;
                let extra = &run.props.link_extra;
                while j < p.runs.len()
                    && p.runs[j].props.link.as_ref() == Some(link)
                    && p.runs[j].props.link_extra == *extra
                {
                    j += 1;
                }
                let inner = self.tracked_runs(&p.runs[i..j]);
                let mut more = String::new();
                if let Some(x) = extra {
                    for (name, v) in [("tgtFrame", &x.frame), ("tooltip", &x.tip)] {
                        if let Some(v) = v {
                            let _ = write!(more, " w:{name}=\"{}\"", escape(v));
                        }
                    }
                }
                if let Some(anchor) = link.strip_prefix('#') {
                    let _ = write!(
                        s,
                        "<w:hyperlink w:anchor=\"{}\"{more}>{inner}</w:hyperlink>",
                        escape(anchor)
                    );
                } else {
                    let id = self.rels.id_for(REL_HYPERLINK, link, true);
                    let _ = write!(
                        s,
                        "<w:hyperlink xmlns:r=\"{R_NS}\" r:id=\"{id}\"{more}>{inner}</w:hyperlink>"
                    );
                }
                i = j;
            } else {
                let mut j = i;
                while j < p.runs.len() && p.runs[j].props.link.is_none() {
                    j += 1;
                }
                let inner = self.tracked_runs(&p.runs[i..j]);
                s.push_str(&inner);
                i = j;
            }
        }
        // A form field whose end was split off ends here (§17.16.18 fldChar).
        for _ in 0..self.form_depth {
            s.push_str("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
        }
        self.form_depth = outer_form;
        // A start whose end was split into another paragraph closes here.
        for _ in 0..self.sdt_depth {
            s.push_str("</w:sdtContent></w:sdt>");
        }
        self.sdt_depth = outer_sdt;
        self.sdt_rich = outer_rich;
        s.push_str("</w:p>");
        s
    }

    /// Runs wrapped in their tracked-change containers: consecutive runs with the same
    /// insertion share one `w:ins`/`w:moveTo` (§17.13.5.18 / §17.13.5.25), deletions a
    /// `w:del`/`w:moveFrom` inside it (§17.13.5.14 / §17.13.5.22).
    fn tracked_runs(&mut self, runs: &[Run]) -> String {
        let mut s = String::new();
        let mut i = 0;
        while i < runs.len() {
            let ins = runs[i].props.ins.clone();
            let mut j = i;
            while j < runs.len() && runs[j].props.ins == ins {
                j += 1;
            }
            let mut inner = String::new();
            let mut k = i;
            while k < j {
                let del = runs[k].props.del.clone();
                let mut m = k;
                let mut x = String::new();
                while m < j && runs[m].props.del == del {
                    x.push_str(&self.run(&runs[m]));
                    m += 1;
                }
                match &del {
                    Some(d) => inner.push_str(&rev_wrap(
                        if d.moved { "moveFrom" } else { "del" },
                        &d.info,
                        &x,
                    )),
                    None => inner.push_str(&x),
                }
                k = m;
            }
            match &ins {
                Some(m) => s.push_str(&rev_wrap(
                    if m.moved { "moveTo" } else { "ins" },
                    &m.info,
                    &inner,
                )),
                None => s.push_str(&inner),
            }
            i = j;
        }
        s
    }

    fn run(&mut self, run: &Run) -> String {
        let rpr = ordered(RPR_ORDER, rpr_children(&run.props));
        let rpr = if rpr.is_empty() {
            String::new()
        } else {
            format!("<w:rPr>{rpr}</w:rPr>")
        };
        // §17.3.3.7 delText / §17.16.13 delInstrText inside w:del.
        let deleted = run.props.del.as_ref().is_some_and(|d| !d.moved);
        let text_tag = if deleted { "delText" } else { "t" };
        // fldSimple may not appear inside a run-level track change (CT_RunTrackChange):
        // tracked fields are written as complex fields (§17.16.18 fldChar).
        let complex_fields = run.props.ins.is_some() || run.props.del.is_some();
        let mut out = String::new();
        let mut cur = String::new();
        let flush = |out: &mut String, cur: &mut String| {
            if !cur.is_empty() {
                let _ = write!(out, "<w:r>{rpr}{cur}</w:r>");
                cur.clear();
            }
        };
        for c in &run.content {
            match c {
                RunContent::Text(t) => {
                    let _ = write!(
                        cur,
                        "<w:{text_tag} xml:space=\"preserve\">{}</w:{text_tag}>",
                        escape(t)
                    );
                }
                RunContent::Tab => cur.push_str("<w:tab/>"),
                RunContent::LineBreak => cur.push_str("<w:br/>"),
                RunContent::PageBreak => cur.push_str("<w:br w:type=\"page\"/>"),
                RunContent::ColumnBreak => cur.push_str("<w:br w:type=\"column\"/>"),
                RunContent::NoBreakHyphen => cur.push_str("<w:noBreakHyphen/>"),
                RunContent::SoftHyphen => cur.push_str("<w:softHyphen/>"),
                RunContent::FootnoteRef(id) => {
                    let _ = write!(cur, "<w:footnoteReference w:id=\"{id}\"/>");
                }
                RunContent::EndnoteRef(id) => {
                    let _ = write!(cur, "<w:endnoteReference w:id=\"{id}\"/>");
                }
                RunContent::NoteMark => cur.push_str(if self.in_endnote {
                    "<w:endnoteRef/>"
                } else {
                    "<w:footnoteRef/>"
                }),
                RunContent::Opaque(r) if bo_model::index::is_ruby_xml(&r.xml) => {
                    // One `w:ruby` stands alone in its run: a second one, or text beside it, is
                    // refused although CT_R (§17.3.2.25) has them as a choice.
                    flush(&mut out, &mut cur);
                    cur.push_str(&deleted_text(&r.xml, deleted));
                    flush(&mut out, &mut cur);
                }
                // The text of a kept `mc:Choice`; text boxes have runs of their own.
                RunContent::Opaque(r)
                    if r.xml.contains("AlternateContent") && !r.xml.contains("txbxContent") =>
                {
                    cur.push_str(&deleted_text(&r.xml, deleted));
                }
                RunContent::Opaque(r) => cur.push_str(&r.xml),
                // §17.3.3.19 object (CORE-EMBED-001); a new linked object goes into the
                // result of a §17.16.5.32 LINK field naming its source.
                RunContent::Image(img) if img.ole.is_some() => {
                    let xml = self.ole_object(img);
                    match img
                        .ole
                        .as_deref()
                        .and_then(|o| o.link.as_ref().map(|l| (o, l)))
                    {
                        Some((o, l)) if img.src.is_none() => {
                            flush(&mut out, &mut cur);
                            let _ = write!(
                                out,
                                "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"/></w:r><w:r>{rpr}<w:instrText xml:space=\"preserve\"> {} </w:instrText></w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r><w:r>{rpr}{xml}</w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>",
                                escape(&bo_model::ole::link_instr(&o.prog_id, l))
                            );
                        }
                        _ => cur.push_str(&xml),
                    }
                }
                RunContent::Image(img) if bo_model::ink::is_ink_name(&img.media) => {
                    let xml = self.ink(img);
                    cur.push_str(&xml);
                }
                RunContent::Image(img) => {
                    let xml = match &img.src {
                        // SmartArt / fallback pictures (media is a drawing part) stay verbatim.
                        Some(r)
                            if !r.xml.is_empty()
                                && img.shape.is_none()
                                && (!Self::image_changed(img)
                                    || (img.media.ends_with(".xml")
                                        && !self.is_canvas(img)
                                        && !bo_model::chart_part::is_chart_name(&img.media))) =>
                        {
                            let xml = self.patched_picture(&r.xml, img);
                            // Text in the choice the picture stands for.
                            if xml.contains("txbxContent") {
                                xml
                            } else {
                                deleted_text(&xml, deleted)
                            }
                        }
                        _ => self.drawing(img),
                    };
                    cur.push_str(&xml);
                }
                // §17.16.5.17 EQ enclosing a character: a complex field, for its frame and its
                // text have sizes of their own; it is drawn from its code and stores no result.
                RunContent::Field { instr, locked, .. }
                    if bo_model::enclose::Enclosed::parse(instr).is_some() =>
                {
                    flush(&mut out, &mut cur);
                    let size = run
                        .props
                        .size
                        .or(self.doc.default_run.size)
                        .map_or(20, |s| s.0);
                    let parts = bo_model::enclose::Enclosed::parse(instr)
                        .map(|e| e.parts(size))
                        .unwrap_or_default();
                    let it = if deleted { "delInstrText" } else { "instrText" };
                    let lock = if *locked { " w:fldLock=\"1\"" } else { "" };
                    let _ = write!(
                        out,
                        "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"{lock}/></w:r>"
                    );
                    for p in parts {
                        let mut props = run.props.clone();
                        if p.half_points != size {
                            props.size = Some(bo_model::HalfPoints(p.half_points));
                        }
                        if p.position.is_some() {
                            props.position = p.position;
                        }
                        if p.frame {
                            props.font_hint = Some("eastAsia".into());
                        }
                        let _ = write!(
                            out,
                            "<w:r><w:rPr>{}</w:rPr><w:{it} xml:space=\"preserve\">{}</w:{it}></w:r>",
                            ordered(RPR_ORDER, rpr_children(&props)),
                            escape(&p.code)
                        );
                    }
                    let _ = write!(out, "<w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>");
                }
                RunContent::Field {
                    instr,
                    cached,
                    locked,
                    ..
                } if complex_fields => {
                    flush(&mut out, &mut cur);
                    let it = if deleted { "delInstrText" } else { "instrText" };
                    // §17.16.18 fldLock on the field's begin character.
                    let lock = if *locked { " w:fldLock=\"1\"" } else { "" };
                    let _ = write!(
                        out,
                        "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"{lock}/></w:r><w:r>{rpr}<w:{it} xml:space=\"preserve\"> {} </w:{it}></w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r><w:r>{rpr}<w:{text_tag} xml:space=\"preserve\">{}</w:{text_tag}></w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>",
                        escape(instr),
                        escape(cached)
                    );
                }
                RunContent::Field {
                    instr,
                    cached,
                    locked,
                    ..
                } => {
                    flush(&mut out, &mut cur);
                    // §17.16.19 fldSimple with cached result.
                    let _ = write!(
                        out,
                        "<w:fldSimple w:instr=\"{}\"{}><w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:fldSimple>",
                        escape(&format!(" {instr} ")),
                        // §17.16.18 fldLock.
                        if *locked { " w:fldLock=\"1\"" } else { "" },
                        escape(cached)
                    );
                }
                RunContent::Markup(r) => {
                    flush(&mut out, &mut cur);
                    out.push_str(&r.xml);
                }
                // §17.13.4.4 / §17.13.4.3: range marks live outside runs.
                RunContent::CommentStart(id) => {
                    flush(&mut out, &mut cur);
                    let _ = write!(out, "<w:commentRangeStart w:id=\"{id}\"/>");
                }
                RunContent::CommentEnd(id) => {
                    flush(&mut out, &mut cur);
                    let _ = write!(out, "<w:commentRangeEnd w:id=\"{id}\"/>");
                }
                // §17.13.4.5 commentReference
                RunContent::CommentRef(id) => {
                    let _ = write!(cur, "<w:commentReference w:id=\"{id}\"/>");
                }
                // §17.5.2.31 sdt around runs; block-level controls are written around the
                // paragraphs (`blocks`).
                RunContent::ControlStart(cc) => {
                    flush(&mut out, &mut cur);
                    if !cc.block {
                        let rich = self.sdt_rich.pop_front().flatten();
                        let pr = sdt_pr(rich.as_ref().unwrap_or(cc));
                        let _ = write!(out, "<w:sdt>{pr}<w:sdtContent>");
                        self.sdt_depth += 1;
                    }
                }
                // §17.16.18 fldChar begin with §17.16.17 ffData, §17.16.23 instrText and the
                // separator of a legacy form field.
                RunContent::FormField(f) => {
                    flush(&mut out, &mut cur);
                    let it = if deleted { "delInstrText" } else { "instrText" };
                    let lock = if f.locked { " w:fldLock=\"1\"" } else { "" };
                    let instr = if f.instr.trim().is_empty() {
                        format!(" {} ", f.kind.keyword())
                    } else {
                        f.instr.clone()
                    };
                    let _ = write!(
                        out,
                        "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"{lock}>{}</w:fldChar></w:r><w:r>{rpr}<w:{it} xml:space=\"preserve\">{}</w:{it}></w:r>",
                        crate::forms::ff_data_xml(f),
                        escape(&instr)
                    );
                    if f.separate || f.is_text() {
                        let _ = write!(
                            out,
                            "<w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r>"
                        );
                    }
                    self.form_depth += 1;
                }
                RunContent::FormEnd => {
                    flush(&mut out, &mut cur);
                    // An end whose begin was removed is dropped.
                    if self.form_depth > 0 {
                        let _ = write!(out, "<w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>");
                        self.form_depth -= 1;
                    }
                }
                RunContent::ControlEnd(block) => {
                    flush(&mut out, &mut cur);
                    // An end whose start was split into another paragraph is dropped.
                    if !block && self.sdt_depth > 0 {
                        out.push_str("</w:sdtContent></w:sdt>");
                        self.sdt_depth -= 1;
                    }
                }
            }
        }
        flush(&mut out, &mut cur);
        if run.content.is_empty() {
            let _ = write!(out, "<w:r>{rpr}</w:r>");
        }
        out
    }

    /// Source drawing XML is reused only when the picture's size/crop/rotation are unchanged.
    fn image_changed(img: &Image) -> bool {
        let Some(src) = &img.src else { return true };
        let x = &src.xml;
        // A moved floating picture (§20.4.2.3 anchor position) is written again; the
        // reader stores the fingerprint of the position it read.
        let moved = src.fingerprint != 0 && src.fingerprint != crate::frame::fingerprint(img);
        // The drawing the reader took the picture from.
        let in_choice = bo_model::chart_part::is_chart_name(&img.media)
            || bo_model::diagram::is_group_name(&img.media);
        moved
            || crate::frame::read(x, in_choice).is_none_or(|f| {
                f.lock_aspect != img.lock_aspect() || f.size != (img.width, img.height)
            })
    }

    /// Source XML of an unmoved picture, patched when its media, adjustments, crop or
    /// crop shape changed (CORE-PIC-001); everything else in it is kept.
    /// Relationship to the original of an artistic effect BlueOffice keeps without drawing
    /// it (layout round 12: an HD Photo `.wdp` stays the picture's `a14:imgLayer` when the
    /// picture markup is written again).
    fn kept_original(
        &mut self,
        a: Option<&bo_model::picture_style::PicArtistic>,
    ) -> Option<String> {
        let o = a?
            .original
            .as_ref()
            .filter(|o| self.doc.media.contains_key(*o))?;
        self.picture_media.insert(o.clone());
        let ext = o.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let rel = if matches!(ext.as_str(), "wdp" | "jxr" | "hdp") {
            REL_HDPHOTO
        } else {
            REL_IMAGE
        };
        Some(self.rels.id_for(rel, o, false))
    }

    fn patched_picture(&mut self, xml: &str, img: &Image) -> String {
        // A picture in a chart, diagram, group or canvas is a part of that object, not `img`.
        if img.media.ends_with(".xml")
            || bo_model::chart_part::is_chart_name(&img.media)
            || bo_model::diagram::is_group_name(&img.media)
        {
            return xml.to_owned();
        }
        let Some(mut p) = crate::picture::read(xml) else {
            return xml.to_owned();
        };
        let format = img.format.as_deref().cloned().unwrap_or_default();
        let resolve = |id: &str| {
            self.rels
                .list
                .iter()
                .find(|r| r.id == id)
                .map(|r| bo_opc::resolve_target(&self.rels.part, &r.target))
        };
        let target = p.embed.as_deref().and_then(resolve);
        // The original picture of a removed background, as a media part (CORE-PIC-002). One the
        // model does not hold (e.g. an HD Photo the reader skips) is not BlueOffice's: its markup
        // stays as it is.
        let mut foreign = false;
        if let Some(r) = p.format.removal.as_mut() {
            r.original = resolve(&r.original).unwrap_or_default();
            foreign = !self.doc.media.contains_key(&r.original);
        }
        if foreign {
            p.format.removal = None;
        }
        // The SVG version ([MS-ODRAWXML] svgBlip) is kept as written: compared by part name.
        if let Some(svg) = p.format.svg.as_mut() {
            *svg = resolve(svg).unwrap_or_default();
        }
        // Round 19: an artistic effect's rendered copy is the blip, the original goes in
        // a14:imgLayer (as the reference writes it).
        let rendered = format
            .artistic
            .as_ref()
            .and_then(|a| a.rendered.clone())
            .filter(|r| self.doc.media.contains_key(r))
            .or_else(|| crate::fxcopy28::copy_of(self.doc, &img.media, Some(&format)));
        if let (Some(a), Some(b)) = (p.format.artistic.as_mut(), format.artistic.as_ref()) {
            a.rendered.clone_from(&b.rendered);
            a.original.clone_from(&b.original);
        }
        let shown = rendered.clone().unwrap_or_else(|| img.media.clone());
        let media_changed = target.is_some_and(|t| t != shown) && !img.media.is_empty();
        let crop = img.crop.filter(|c| c.iter().any(|v| *v != 0));
        if !media_changed && p.format == format && p.crop == crop {
            return xml.to_owned();
        }
        let embed = media_changed.then(|| self.rels.id_for(REL_IMAGE, &shown, false));
        // A copy that is the picture itself (original not drawable, layout round 11)
        // keeps the layer as written.
        let art_layer = rendered
            .as_ref()
            .filter(|r| **r != img.media)
            .map(|_| self.rels.id_for(REL_IMAGE, &img.media, false))
            .or_else(|| self.kept_original(format.artistic.as_ref()));
        let rid = format
            .removal
            .as_ref()
            .map(|r| self.rels.id_for(REL_IMAGE, &r.original, false));
        let layer = match (&rid, foreign) {
            (Some(r), _) => crate::picture::Layer::Set(r),
            (None, true) => crate::picture::Layer::Keep,
            (None, false) => crate::picture::Layer::Clear,
        };
        let svg = format
            .svg
            .as_ref()
            .filter(|s| self.doc.media.contains_key(*s))
            .map(|s| self.rels.id_for(REL_IMAGE, s, false));
        crate::picture::patch(
            xml,
            embed.as_deref(),
            &format,
            crop,
            layer,
            svg.as_deref(),
            art_layer.as_deref(),
        )
        .unwrap_or_else(|| xml.to_owned())
    }

    /// `w:object` of an embedded or linked object: the source XML while the object is
    /// unchanged, else a new one (§17.3.3.19).
    fn ole_object(&mut self, img: &Image) -> String {
        if let Some(r) = img
            .src
            .as_ref()
            .filter(|r| !r.xml.is_empty() && r.fingerprint == crate::ole::object_fingerprint(img))
        {
            return r.xml.to_string();
        }
        let Some(ole) = img.ole.as_deref() else {
            return String::new();
        };
        let image_rid = self.rels.id_for(REL_IMAGE, &img.media, false);
        let object_rid = match &ole.link {
            // ECMA-376 Part 2, §9.3.2: an external target is a URI.
            Some(l) => self
                .rels
                .id_for(bo_model::ole::REL_OLE_OBJECT, &file_uri(&l.source), true),
            None if ole.package.to_ascii_lowercase().ends_with(".bin") => {
                self.rels
                    .id_for(bo_model::ole::REL_OLE_OBJECT, &ole.package, false)
            }
            None => self
                .rels
                .id_for(bo_model::ole::REL_PACKAGE, &ole.package, false),
        };
        self.drawing_id += 1;
        let place = Self::vml_place(img, self.drawing_id);
        crate::ole::object_xml(img, &image_rid, &object_rid, self.drawing_id, &place)
    }

    /// Generate a `w:drawing` for a picture (§20.4.2.8 inline / §20.4.2.3 anchor).
    fn drawing(&mut self, img: &Image) -> String {
        if let Some(s) = &img.shape {
            // Shapes / text boxes: unchanged ⇒ source XML; else a new `wps:wsp`.
            if let Some(r) = img.src.as_ref().filter(|r| {
                !r.xml.is_empty() && r.fingerprint == crate::shape::shape_fingerprint(img)
            }) {
                return r.xml.to_string();
            }
            if let Some(art) = &s.art {
                return self.vml_art(img, s, art);
            }
            let txbx = s.text.as_ref().map(|b| {
                if b.is_empty() {
                    "<w:p/>".to_owned()
                } else {
                    self.blocks(b)
                }
            });
            self.drawing_id += 1;
            let id = self.drawing_id;
            // Round 20: a picture fill's media part.
            let rid = s
                .style
                .as_deref()
                .and_then(|st| st.picture.as_ref())
                .filter(|p| self.doc.media.contains_key(&p.media))
                .map(|p| {
                    self.picture_media.insert(p.media.clone());
                    self.rels.id_for(REL_IMAGE, &p.media, false)
                });
            let graphic = crate::shape::shape_graphic(img, s, id, txbx.as_deref(), rid.as_deref());
            return self.frame(img, id, "Shape", &graphic);
        }
        if bo_model::diagram::is_group_name(&img.media) {
            if let Some(xml) = self.shape_group(img) {
                return xml;
            }
        }
        if let Some(names) = crate::diagram::own_parts(self.doc, img) {
            return self.diagram(img, &names);
        }
        if bo_model::chart_part::is_chart_name(&img.media) {
            if let Some(ex) = self
                .doc
                .media
                .get(&img.media)
                .filter(|b| bo_model::chart_part::is_chart_xml(b))
                .map(|b| bo_model::chart_part::is_chartex_xml(b))
            {
                return self.chart(img, ex);
            }
        }
        self.drawing_id += 1;
        let id = self.drawing_id;
        self.picture_media.insert(img.media.clone());
        // Round 19: an artistic effect's rendered copy is the blip, the original goes in
        // a14:imgLayer (as the reference writes it).
        let rendered = img
            .format
            .as_deref()
            .and_then(|f| f.artistic.as_ref())
            .and_then(|a| a.rendered.clone())
            .filter(|r| self.doc.media.contains_key(r))
            .or_else(|| crate::fxcopy28::copy_of(self.doc, &img.media, img.format.as_deref()));
        // A copy that is the picture itself (original not drawable, layout round 11)
        // keeps the layer as written.
        let art_layer = rendered
            .as_ref()
            .filter(|r| **r != img.media)
            .map(|_| self.rels.id_for(REL_IMAGE, &img.media, false))
            .or_else(|| {
                self.kept_original(img.format.as_deref().and_then(|f| f.artistic.as_ref()))
            });
        if let Some(r) = &rendered {
            self.picture_media.insert(r.clone());
        }
        let rid = self
            .rels
            .id_for(REL_IMAGE, rendered.as_ref().unwrap_or(&img.media), false);
        let (cx, cy) = (img.width.0, img.height.0);
        let crop = img.crop.map_or(String::new(), |c| {
            format!(
                "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
                c[0], c[1], c[2], c[3]
            )
        });
        let rot = if img.rotation == 0 {
            String::new()
        } else {
            format!(" rot=\"{}\"", img.rotation)
        };
        // §20.1.7.6 xfrm flipH / flipV.
        let mut rot = rot;
        if let Some(f) = img.format.as_deref() {
            if f.flip_h {
                rot.push_str(" flipH=\"1\"");
            }
            if f.flip_v {
                rot.push_str(" flipV=\"1\"");
            }
        }
        // §20.1.8.13 blip children (colour transforms, a14 effects) and the
        // §20.1.9.18 prstGeom the picture is cropped to (CORE-PIC-001).
        let layer = img
            .format
            .as_deref()
            .and_then(|f| f.removal.as_ref())
            .map(|r| self.rels.id_for(REL_IMAGE, &r.original, false));
        // [MS-ODRAWXML] asvg:svgBlip: the SVG version next to the PNG fallback.
        let svg = img
            .format
            .as_deref()
            .and_then(|f| f.svg.as_ref())
            .filter(|s| self.doc.media.contains_key(*s))
            .map(|s| self.rels.id_for(REL_IMAGE, s, false));
        let fx = img
            .format
            .as_deref()
            .map(|f| {
                crate::picture::blip_children_xml(
                    f,
                    layer.as_deref(),
                    svg.as_deref(),
                    art_layer.as_deref(),
                )
            })
            .unwrap_or_default();
        let prst = escape(
            img.format
                .as_deref()
                .and_then(|f| f.shape.as_deref())
                .unwrap_or("rect"),
        );
        // Round 19: Picture Border and Picture Effects after the geometry.
        let style = img
            .format
            .as_deref()
            .map(crate::picstyle::sp_pr_xml)
            .unwrap_or_default();
        let graphic = format!(
            "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{PIC_NS}\"><pic:pic xmlns:pic=\"{PIC_NS}\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Picture {id}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip xmlns:r=\"{R_NS}\" r:embed=\"{rid}\">{fx}</a:blip>{crop}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm{rot}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>{style}</pic:spPr></pic:pic></a:graphicData></a:graphic>"
        );
        self.frame(img, id, "Picture", &graphic)
    }

    /// A drawing canvas: resized, what is on it is written anew at its new size.
    fn is_canvas(&self, img: &Image) -> bool {
        bo_model::diagram::is_group_name(&img.media)
            && (self.doc.media.get(&img.media)).is_some_and(|t| crate::canvas::is_canvas(t))
    }

    /// A group of shapes (CORE-SMART-004, a diagram converted to shapes): a `wpg:wgp`
    /// ([MS-ODRAWXML] wordprocessingGroup) written from the group's shape tree (`crate::group`);
    /// the pictures of its shapes become image relationships of this part.
    fn shape_group(&mut self, img: &Image) -> Option<String> {
        let bytes = self.doc.media.get(&img.media)?.clone();
        self.drawing_id += 1;
        let id = self.drawing_id;
        let mut next = id + 1;
        let mut pictures: Vec<String> = Vec::new();
        let mut charts: Vec<String> = Vec::new();
        let canvas = crate::canvas::is_canvas(&bytes);
        let ink: std::collections::BTreeMap<String, String> = if canvas {
            crate::canvas::canvas_ink(&bytes)
                .into_iter()
                .filter_map(|i| {
                    let b = self.doc.media.get(&i.part)?.clone();
                    let rid = self.ink_rel(&i.part, &b);
                    Some((i.part, rid))
                })
                .collect()
        } else {
            std::collections::BTreeMap::new()
        };
        let size = (img.width.0, img.height.0);
        let graphic = {
            let (rels, media) = (&mut self.rels, &self.doc.media);
            let mut blip = |name: &str| {
                if let Some(rid) = ink.get(name) {
                    return Some(rid.clone());
                }
                media.contains_key(name).then(|| {
                    if bo_model::chart_part::is_chart_name(name) {
                        charts.push(name.to_owned());
                        return rels.id_for(bo_model::chart_part::REL_CHART, name, false);
                    }
                    pictures.push(name.to_owned());
                    rels.id_for(REL_IMAGE, name, false)
                })
            };
            if canvas {
                {
                    let part = |n: &str| media.get(n).map(|b| b.to_vec());
                    crate::canvas::canvas_graphic(&bytes, size, &mut next, &mut blip, &part)?
                }
            } else {
                crate::group::group_graphic(&bytes, size, &mut next, &mut blip)?
            }
        };
        self.drawing_id = next - 1;
        self.picture_media.extend(pictures);
        self.chart_media.extend(charts);
        if canvas {
            let frame = self.frame(img, id, "Canvas", &graphic);
            let part = |n: &str| self.doc.media.get(n).map(|b| b.to_vec());
            let place = Self::vml_place(img, id);
            return Some(crate::canvas::alternate(
                &frame, &bytes, size, id, &place, &part,
            ));
        }
        Some(self.frame(img, id, "Group", &graphic))
    }

    /// A SmartArt frame BlueOffice created or edited (CORE-SMART-005): `a:graphicData` with
    /// `dgm:relIds` (ECMA-376 Part 1, §21.4.2.6) naming the data model, layout, quick style and
    /// colours parts, plus the drawing part relationship ([MS-ODRAWXML] diagramDrawing) that the
    /// data model's `dsp:dataModelExt@relId` names; `names` in `DiagramPart::ALL` order.
    fn diagram(&mut self, img: &Image, names: &[String; 5]) -> String {
        use bo_model::diagram::{self, DiagramPart};
        let ids: Vec<String> = DiagramPart::ALL
            .iter()
            .zip(names)
            .map(|(k, n)| {
                if self.doc.media.contains_key(n) {
                    self.rels.id_for(&k.rel_type(), n, false)
                } else {
                    // A diagram without a drawing part, laid out when it is opened.
                    String::new()
                }
            })
            .collect();
        for (k, n) in DiagramPart::ALL.iter().zip(names) {
            let Some(bytes) = self.doc.media.get(n) else {
                continue;
            };
            let bytes = if *k == DiagramPart::Data {
                diagram::set_drawing_rel(bytes, &ids[4])
            } else {
                bytes.as_ref().clone()
            };
            self.diagram_parts.insert(n.clone(), bytes);
            // The part's own relationships (ECMA-376 Part 2): the images of its picture fills
            // (§20.1.8.14 blipFill of a node's `dgm:spPr` / of its shape in the drawing part).
            let rels = crate::diagram::rels_name(n);
            if let Some(r) = self.doc.media.get(&rels) {
                self.diagram_parts.insert(rels, r.as_ref().clone());
            }
        }
        self.drawing_id += 1;
        let id = self.drawing_id;
        let graphic = format!(
            "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{}\">{}</a:graphicData></a:graphic>",
            diagram::URI_DIAGRAM,
            diagram::rel_ids_xml(&ids[0], &ids[1], &ids[2], &ids[3])
        );
        self.frame(img, id, "Diagram", &graphic)
    }

    /// A chart frame (ECMA-376 Part 1, §21.2.2.27 chart in `a:graphicData`); a chartex frame
    /// ([MS-ODRAWXML] 2.24 `cx:chart`) goes into an `mc:AlternateContent` choice (Part 3, §10.2.1)
    /// requiring its chartex namespace, with a text fallback.
    fn chart(&mut self, img: &Image, ex: bool) -> String {
        use bo_model::chart_part as cp;
        let rel = if ex { cp::REL_CHARTEX } else { cp::REL_CHART };
        let rid = self.rels.id_for(rel, &img.media, false);
        self.chart_media.insert(img.media.clone());
        self.drawing_id += 1;
        let id = self.drawing_id;
        let (uri, inner) = if ex {
            (
                cp::NS_CX,
                format!(
                    "<cx:chart xmlns:cx=\"{}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"/>",
                    cp::NS_CX
                ),
            )
        } else {
            (
                cp::URI_CHART,
                format!(
                    "<c:chart xmlns:c=\"{}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"/>",
                    cp::URI_CHART
                ),
            )
        };
        let graphic = format!(
            "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{uri}\">{inner}</a:graphicData></a:graphic>"
        );
        let frame = self.frame(img, id, "Chart", &graphic);
        if !ex {
            return frame;
        }
        let layout = self
            .doc
            .media
            .get(&img.media)
            .map(|b| cp::chartex_layout(b))
            .unwrap_or_default();
        let (prefix, ns) = cp::chartex_requires(&layout);
        format!(
            "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:{prefix}=\"{ns}\" Requires=\"{prefix}\">{frame}</mc:Choice><mc:Fallback><w:t xml:space=\"preserve\">{}</w:t></mc:Fallback></mc:AlternateContent>",
            escape(cp::CHARTEX_FALLBACK)
        )
    }

    /// Relationship id of the InkML `bytes`, known as `name`, whose part is written with the file.
    fn ink_rel(&mut self, name: &str, bytes: &std::sync::Arc<Vec<u8>>) -> String {
        // A part of that name in the source file may hold other ink (inside a canvas, say).
        let mut part = name.to_owned();
        let mut n = 1;
        while self.pkg.part(&part).is_some_and(|p| p.data != **bytes)
            || self.ink_parts.get(&part).is_some_and(|b| b != bytes)
        {
            part = bo_model::ink::ink_name("/word", n);
            n += 1;
        }
        let rid = self.rels.id_for(bo_drawingml::ink::REL_TYPE, &part, false);
        self.ink_parts.insert(part, bytes.clone());
        rid
    }

    /// An ink frame: its source XML while it is unchanged, else a new one (`crate::ink`).
    fn ink(&mut self, img: &Image) -> String {
        if let Some(r) = img
            .src
            .as_ref()
            .filter(|r| !r.xml.is_empty() && r.fingerprint == crate::ink::ink_fingerprint(img))
        {
            return r.xml.to_string();
        }
        let Some(bytes) = self.doc.media.get(&img.media).cloned() else {
            return String::new();
        };
        let rid = self.ink_rel(&img.media, &bytes);
        self.drawing_id += 1;
        let id = self.drawing_id;
        let frame = self.frame(img, id, "Ink", &crate::ink::ink_graphic(img, &rid));
        let place = Self::vml_place(img, id);
        let fallback = crate::ink::fallback_vml(&bytes, img, id, &place).unwrap_or_default();
        crate::ink::alternate(&frame, &fallback)
    }

    /// Position style of a VML shape (ECMA-376 Part 4, §19.1.2.19 shape `style`).
    fn vml_place(img: &Image, id: u32) -> String {
        let pt = |e: bo_model::Emu| {
            let v = (f64::from(e.to_pt()) * 100.0).round() / 100.0;
            format!("{v}pt")
        };
        if img.anchor.is_none() {
            return format!("width:{};height:{}", pt(img.width), pt(img.height));
        }
        let mut style = String::from("position:absolute");
        let a = img.anchor.clone().unwrap_or_default();
        let _ = write!(
            style,
            ";margin-left:{};margin-top:{};width:{};height:{}",
            pt(a.x),
            pt(a.y),
            pt(img.width),
            pt(img.height)
        );
        if img.rotation != 0 {
            let deg = f64::from(img.rotation) / 60_000.0;
            let _ = write!(style, ";rotation:{deg}");
        }
        // z-index below 0 puts the shape behind the text.
        let z = if a.behind {
            -251_650_000 + i64::from(id)
        } else {
            i64::from(id)
        };
        let _ = write!(style, ";z-index:{z}");
        // Office VML extension: alignment and reference of the position.
        let rel = |r: &str, text: &'static str| match r {
            "page" => "page",
            "margin" => "margin",
            _ => text,
        };
        if let Some(al) = &a.h_align {
            let _ = write!(style, ";mso-position-horizontal:{}", escape(al));
        }
        let _ = write!(
            style,
            ";mso-position-horizontal-relative:{}",
            rel(&a.h_relative, "text")
        );
        if let Some(al) = &a.v_align {
            let _ = write!(style, ";mso-position-vertical:{}", escape(al));
        }
        let _ = write!(
            style,
            ";mso-position-vertical-relative:{}",
            rel(&a.v_relative, "text")
        );
        style
    }

    /// A text-path or picture shape (watermarks) as VML in `w:pict` (ECMA-376 Part 1,
    /// §17.3.3.19 pict; Part 4, §19.1.2.19 shape, §19.1.2.23 textpath, §19.1.2.11
    /// imagedata, §19.1.2.5 fill, §19.1.2.14 path). Namespaces are declared on the
    /// `w:pict` element so the part's root need not know VML.
    fn vml_art(&mut self, img: &Image, s: &bo_model::Shape, art: &bo_model::ShapeArt) -> String {
        const V_NS: &str = "urn:schemas-microsoft-com:vml";
        const O_NS: &str = "urn:schemas-microsoft-com:office:office";
        self.drawing_id += 1;
        let id = self.drawing_id;
        // An inline signature line has only a size (§19.1.2.19 shape style).
        if let (Some(line), Some(p), None) = (&art.signature_line, &art.picture, &img.anchor) {
            return self.vml_signature_line(img, line, p, id);
        }
        let style = Self::vml_place(img, id);
        let name = if art.watermark {
            format!("BlueOfficeWatermark{id}")
        } else {
            format!("BlueOfficeArt{id}")
        };
        let mut x = format!("<w:pict xmlns:v=\"{V_NS}\" xmlns:o=\"{O_NS}\">");
        let opacity = if art.opacity < 1000 {
            format!("<v:fill opacity=\"{}\"/>", f64::from(art.opacity) / 1000.0)
        } else {
            String::new()
        };
        if let Some(t) = &art.text {
            let fill = s.fill.unwrap_or(bo_model::Color {
                r: 192,
                g: 192,
                b: 192,
            });
            let mut font = format!("font-family:&quot;{}&quot;;font-size:1pt", escape(&t.font));
            if t.bold {
                font.push_str(";font-weight:bold");
            }
            if t.italic {
                font.push_str(";font-style:italic");
            }
            // §19.1.2.23 trim: kept so the text's ink still fills the box when read again.
            let trim = if t.trim {
                " trim=\"t\" fitpath=\"t\""
            } else {
                ""
            };
            let _ = write!(
                x,
                "<v:shape id=\"{name}\" o:spt=\"136\" style=\"{style}\" o:allowincell=\"f\" fillcolor=\"#{}\" stroked=\"f\" coordsize=\"21600,21600\" path=\"m0,10800l21600,10800e\">{opacity}<v:path textpathok=\"t\"/><v:textpath on=\"t\" fitshape=\"t\" style=\"{font}\"{trim} string=\"{}\"/></v:shape>",
                fill.to_hex(),
                escape(&t.text)
            );
        } else if let Some(p) = &art.picture {
            let rid = self.rels.id_for(REL_IMAGE, p, false);
            // §19.1.2.11 imagedata gain / blacklevel: lower contrast, lighter picture.
            let wash = if art.washout {
                " gain=\"0.3\" blacklevel=\"0.35\""
            } else {
                ""
            };
            let line = art
                .signature_line
                .as_deref()
                .map(signature_line_xml)
                .unwrap_or_default();
            let _ = write!(
                x,
                "<v:shape id=\"{name}\" o:spt=\"75\" style=\"{style}\" o:allowincell=\"f\" stroked=\"f\" filled=\"f\" coordsize=\"21600,21600\" path=\"m0,0l21600,0,21600,21600,0,21600xe\"><v:imagedata xmlns:r=\"{R_NS}\" r:id=\"{rid}\" o:title=\"\"{wash}/>{line}</v:shape>"
            );
        }
        x.push_str("</w:pict>");
        x
    }

    /// An inline signature line: a VML picture shape (Part 4, §19.1.2.19 shape,
    /// §19.1.2.11 imagedata) holding `o:signatureline` (§19.2.2.30).
    fn vml_signature_line(
        &mut self,
        img: &Image,
        line: &bo_model::SignatureLine,
        picture: &str,
        id: u32,
    ) -> String {
        const V_NS: &str = "urn:schemas-microsoft-com:vml";
        const O_NS: &str = "urn:schemas-microsoft-com:office:office";
        let pt = |e: bo_model::Emu| {
            let v = (f64::from(e.to_pt()) * 100.0).round() / 100.0;
            format!("{v}pt")
        };
        let rid = self.rels.id_for(REL_IMAGE, picture, false);
        format!(
            "<w:pict xmlns:v=\"{V_NS}\" xmlns:o=\"{O_NS}\"><v:shape id=\"BlueOfficeSignatureLine{id}\" o:spt=\"75\" style=\"width:{};height:{}\" stroked=\"f\" filled=\"f\" coordsize=\"21600,21600\" path=\"m0,0l21600,0,21600,21600,0,21600xe\"><v:imagedata xmlns:r=\"{R_NS}\" r:id=\"{rid}\" o:title=\"\"/>{}</v:shape></w:pict>",
            pt(img.width),
            pt(img.height),
            signature_line_xml(line)
        )
    }

    /// `w:drawing` with `graphic` placed inline (§20.4.2.8) or anchored (§20.4.2.3).
    fn frame(&mut self, img: &Image, id: u32, kind: &str, graphic: &str) -> String {
        let (cx, cy) = (img.width.0, img.height.0);
        let descr = escape(&img.description);
        // §20.4.2.5 docPr: the object's own name, and whether it is hidden.
        let label = img.label.as_deref();
        let name = match label.filter(|l| !l.name.is_empty()) {
            Some(l) => escape(&l.name),
            None => format!("{kind} {id}"),
        };
        let hidden = if label.is_some_and(|l| l.hidden) {
            " hidden=\"1\""
        } else {
            ""
        };
        // §21.1.2.3.5 hlinkClick: the link of the object.
        let link = img.link().map_or(String::new(), |l| {
            let rid = self.rels.id_for(REL_HYPERLINK, &l.target, true);
            let mut more = String::new();
            if let Some(x) = &l.extra {
                for (name, v) in [("tgtFrame", &x.frame), ("tooltip", &x.tip)] {
                    if let Some(v) = v {
                        let _ = write!(more, " {name}=\"{}\"", escape(v));
                    }
                }
            }
            format!("<a:hlinkClick xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"{more}/>")
        });
        // Round 19: §20.4.2.6 effectExtent, the room the picture's effects take.
        let [el, et, er, eb] = img
            .format
            .as_deref()
            .and_then(|f| f.effect_extent)
            .or_else(|| {
                // Layout round 14: the effectExtent of an anchored shape / text box.
                img.anchor
                    .as_ref()
                    .map(|a| a.effect.map(|e| e.0))
                    .filter(|e| *e != [0; 4])
            })
            .unwrap_or([0; 4]);
        let ext = format!("<wp:effectExtent l=\"{el}\" t=\"{et}\" r=\"{er}\" b=\"{eb}\"/>");
        // §20.4.2.4 cNvGraphicFramePr with §20.1.2.2.19 graphicFrameLocks.
        let locks = img.lock_aspect().map(|l| {
            format!(
                "<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"{A_NS}\" noChangeAspect=\"{}\"/></wp:cNvGraphicFramePr>",
                u8::from(l)
            )
        });
        match &img.anchor {
            None => format!(
                "<w:drawing><wp:inline xmlns:wp=\"{WP_NS}\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>{ext}<wp:docPr id=\"{id}\" name=\"{name}\" descr=\"{descr}\"{hidden}>{link}</wp:docPr>{}{graphic}</wp:inline></w:drawing>",
                locks.unwrap_or_default()
            ),
            Some(a) => {
                // §20.4.3.7 ST_WrapText
                let side = match a.wrap_text {
                    WrapText::BothSides => "bothSides",
                    WrapText::Left => "left",
                    WrapText::Right => "right",
                    WrapText::Largest => "largest",
                };
                let [dt, db, dl, dr] = a.dist.map(|d| d.0);
                // §20.4.2.3 relativeHeight: the stacking order the model holds, else the
                // drawing's number (later objects over earlier ones).
                let z = if a.relative_height > 0 {
                    a.relative_height
                } else {
                    id
                };
                let wrap = match a.wrap {
                    Wrap::None => "<wp:wrapNone/>".to_owned(),
                    // §20.4.2.17 wrapSquare
                    Wrap::Square => format!("<wp:wrapSquare wrapText=\"{side}\"/>"),
                    // §20.4.2.20 wrapTight with its §20.4.2.16 wrapPolygon: the
                    // points read from the file (§20.4.2.14 start, §20.4.2.9
                    // lineTo), else the rectangle of the bounding box.
                    Wrap::Tight | Wrap::Through => {
                        // §20.4.2.18 wrapThrough takes the same polygon.
                        let el = if a.wrap == Wrap::Through {
                            "wrapThrough"
                        } else {
                            "wrapTight"
                        };
                        let pts: Vec<(i64, i64)> = if a.polygon_points.len() >= 3 {
                            a.polygon_points.clone()
                        } else {
                            let [x0, y0, x1, y1] = a.polygon.unwrap_or([0, 0, 21_600, 21_600]);
                            vec![(x0, y0), (x0, y1), (x1, y1), (x1, y0), (x0, y0)]
                        };
                        let mut poly = String::new();
                        for (i, (x, y)) in pts.iter().enumerate() {
                            let tag = if i == 0 { "start" } else { "lineTo" };
                            poly.push_str(&format!("<wp:{tag} x=\"{x}\" y=\"{y}\"/>"));
                        }
                        let edited = u8::from(a.polygon_points.len() >= 3);
                        format!("<wp:{el} wrapText=\"{side}\"><wp:wrapPolygon edited=\"{edited}\">{poly}</wp:wrapPolygon></wp:{el}>")
                    }
                    Wrap::TopAndBottom => "<wp:wrapTopAndBottom/>".to_owned(),
                };
                // §20.4.2.1 / §20.4.2.2 align, else §20.4.2.12 posOffset.
                let pos = |align: &Option<String>, off: i64| match align {
                    Some(al) => format!("<wp:align>{}</wp:align>", escape(al)),
                    None => format!("<wp:posOffset>{off}</wp:posOffset>"),
                };
                // Percentages ([MS-DOCX] wp14): a position with the offset from the page for
                // applications that do not know them, sizes after the graphic.
                let p = img.percents();
                let ns = if p.is_empty() {
                    String::new()
                } else {
                    format!(" xmlns:mc=\"{MC_NS}\" xmlns:wp14=\"{WP14_NS}\" mc:Ignorable=\"wp14\"")
                };
                let place = |tag: &str, axis: &str, plain: String, p: &Option<bo_model::relative::Percent>| match p {
                    Some(p) => format!(
                        "<mc:AlternateContent><mc:Choice Requires=\"wp14\"><wp:{tag} relativeFrom=\"{}\"><wp14:pctPos{axis}Offset>{}</wp14:pctPos{axis}Offset></wp:{tag}></mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>",
                        escape(&p.relative),
                        p.value
                    ),
                    None => plain,
                };
                let size = |axis: &str, side: &str, p: &Option<bo_model::relative::Percent>| {
                    p.as_ref().map_or_else(String::new, |p| {
                        format!(
                            "<wp14:sizeRel{axis} relativeFrom=\"{}\"><wp14:pct{side}>{}</wp14:pct{side}></wp14:sizeRel{axis}>",
                            escape(&p.relative),
                            p.value
                        )
                    })
                };
                let h = format!(
                    "<wp:positionH relativeFrom=\"{}\">{}</wp:positionH>",
                    escape(&a.h_relative),
                    pos(&a.h_align, a.x.0)
                );
                let v = format!(
                    "<wp:positionV relativeFrom=\"{}\">{}</wp:positionV>",
                    escape(&a.v_relative),
                    pos(&a.v_align, a.y.0)
                );
                format!(
                    "<w:drawing><wp:anchor xmlns:wp=\"{WP_NS}\"{ns} distT=\"{dt}\" distB=\"{db}\" distL=\"{dl}\" distR=\"{dr}\" simplePos=\"0\" relativeHeight=\"{z}\" behindDoc=\"{}\" locked=\"{}\" layoutInCell=\"{}\" allowOverlap=\"{}\"><wp:simplePos x=\"0\" y=\"0\"/>{}{}<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>{ext}{wrap}<wp:docPr id=\"{id}\" name=\"{name}\" descr=\"{descr}\"{hidden}>{link}</wp:docPr>{}{graphic}{}{}</wp:anchor></w:drawing>",
                    u8::from(a.behind),
                    u8::from(a.flags.locked),
                    u8::from(!a.flags.out_of_cell),
                    u8::from(!a.flags.no_overlap),
                    place("positionH", "H", h, &p.x),
                    place("positionV", "V", v, &p.y),
                    locks.unwrap_or_else(|| "<wp:cNvGraphicFramePr/>".to_owned()),
                    size("H", "Width", &p.width),
                    size("V", "Height", &p.height)
                )
            }
        }
    }

    // ------------------------------------------------------------ table

    fn table(&mut self, t: &Table) -> String {
        let mut s = String::from("<w:tbl>");
        let tblpr = ordered(TBLPR_ORDER, tblpr_children(&t.props));
        let _ = write!(s, "<w:tblPr>{tblpr}</w:tblPr><w:tblGrid>");
        let cols = |s: &mut String, grid: &[bo_model::Twips]| {
            for g in grid {
                let _ = write!(s, "<w:gridCol w:w=\"{}\"/>", g.0);
            }
        };
        cols(&mut s, &t.grid);
        // §17.13.5.33 tblGridChange (CT_Markup: only w:id) with the previous grid.
        if let Some(gc) = &t.grid_change {
            let _ = write!(
                s,
                "<w:tblGridChange w:id=\"{}\"><w:tblGrid>",
                unique_id(gc.info.id)
            );
            cols(&mut s, &gc.old);
            s.push_str("</w:tblGrid></w:tblGridChange>");
        }
        s.push_str("</w:tblGrid>");
        // Row-level content controls (§17.5.2.32 sdt, CT_SdtContentRow) open before their
        // first row and close after their last one; kept balanced whatever the edits did.
        let mut open_rows = 0usize;
        for row in &t.rows {
            for cc in &row.props.controls {
                let rich = plain_controls::row(cc);
                let pr = sdt_pr(rich.as_ref().unwrap_or(cc));
                let _ = write!(s, "<w:sdt>{pr}<w:sdtContent>");
                open_rows += 1;
            }
            self.table_row(&mut s, row);
            for _ in 0..usize::from(row.props.controls_end).min(open_rows) {
                s.push_str("</w:sdtContent></w:sdt>");
                open_rows -= 1;
            }
        }
        for _ in 0..open_rows {
            s.push_str("</w:sdtContent></w:sdt>");
        }
        s.push_str("</w:tbl>");
        s
    }

    /// One §17.4.79 tr.
    fn table_row(&mut self, s: &mut String, row: &bo_model::Row) {
        {
            s.push_str("<w:tr>");
            // CT_Row (§17.4.79): the exceptions (§17.4.61 tblPrEx) come before w:trPr, what
            // stood between the cells (bookmarks, moved ranges) after it.
            let unknown = |kind: RowPart| {
                (row.props.unknown.iter())
                    .filter(move |r| row_part(&raw_local_name(&r.xml)) == Some(kind))
                    .map(|r| r.xml.to_string())
            };
            s.extend(unknown(RowPart::Exceptions));
            // CT_TrPrBase children (§17.4.82 trPr).
            let base =
                |header: bool, cant_split: bool, height: Option<(bo_model::Twips, HeightRule)>| {
                    let mut v: Vec<String> = Vec::new();
                    if cant_split {
                        v.push("<w:cantSplit/>".into());
                    }
                    if let Some((h, rule)) = height {
                        v.push(format!(
                            "<w:trHeight w:val=\"{}\"{}/>",
                            h.0,
                            if rule == HeightRule::Exact {
                                " w:hRule=\"exact\""
                            } else {
                                ""
                            }
                        ));
                    }
                    if header {
                        v.push("<w:tblHeader/>".into());
                    }
                    v
                };
            let mut trpr = base(row.props.header, row.props.cant_split, row.props.height);
            for (skip, grid, width) in [
                (row.props.before, "gridBefore", "wBefore"),
                (row.props.after, "gridAfter", "wAfter"),
            ] {
                if skip.cols > 0 {
                    trpr.push(format!("<w:{grid} w:val=\"{}\"/>", skip.cols));
                    trpr.extend(skip.width.map(|w| width_xml(width, w)));
                }
            }
            trpr.extend(unknown(RowPart::Properties));
            // CT_TrPr: §17.13.5.19 ins, §17.13.5.12 del, then §17.13.5.37 trPrChange.
            if let Some(m) = &row.props.ins {
                trpr.push(format!("<w:ins{}/>", rev_attrs(&m.info)));
            }
            if let Some(m) = &row.props.del {
                trpr.push(format!("<w:del{}/>", rev_attrs(&m.info)));
            }
            if let Some(ch) = &row.props.change {
                trpr.push(format!(
                    "<w:trPrChange{}><w:trPr>{}</w:trPr></w:trPrChange>",
                    rev_attrs(&ch.info),
                    base(ch.header, ch.cant_split, ch.height).concat()
                ));
            }
            if !trpr.is_empty() {
                let _ = write!(s, "<w:trPr>{}</w:trPr>", trpr.concat());
            }
            s.extend(unknown(RowPart::Content));
            for c in &row.cells {
                s.push_str(&self.cell(c));
            }
            s.push_str("</w:tr>");
        }
    }

    fn cell(&mut self, c: &Cell) -> String {
        let items = tcpr_items(&c.props);
        let tcpr = ordered(TCPR_ORDER, items);
        let mut content = self.blocks(&c.blocks);
        // §17.4.66: a cell must end with a paragraph.
        if !matches!(
            c.blocks.last(),
            Some(Block::Paragraph(_) | Block::Opaque(_))
        ) {
            content.push_str("<w:p/>");
        }
        let mut out = String::new();
        // §17.5.2.32 cell-level content controls (CT_SdtCell) around the cell.
        for cc in &c.props.controls {
            let rich = plain_controls::cell(cc, &c.blocks);
            let pr = sdt_pr(rich.as_ref().unwrap_or(cc));
            let _ = write!(out, "<w:sdt>{pr}<w:sdtContent>");
        }
        let _ = write!(out, "<w:tc><w:tcPr>{tcpr}</w:tcPr>{content}</w:tc>");
        for _ in &c.props.controls {
            out.push_str("</w:sdtContent></w:sdt>");
        }
        out
    }

    /// Root start tag of a part written again: that of the part it was read from (its
    /// namespace declarations serve the verbatim content), completed with the ones
    /// generated content uses.
    fn part_root(&self, src_part: Option<&str>, tag: &str) -> String {
        let read = src_part.and_then(|src| self.pkg.part(src)).and_then(|p| {
            let x = String::from_utf8_lossy(&p.data).into_owned();
            let at = find_element(&x, &format!("w:{tag}"))?;
            let end = at + x[at..].find('>')?;
            Some(x[at..end].trim_end_matches('/').to_owned() + ">")
        });
        let mut root = read.unwrap_or_else(|| format!("<w:{tag} xmlns:w=\"{W_NS}\">"));
        for (prefix, ns) in [("r", R_NS), ("wp", WP_NS), ("a", A_NS), ("pic", PIC_NS)] {
            root = with_namespace(&root, prefix, ns);
        }
        root
    }

    // ------------------------------------------------------------ sections

    fn sect_pr(&mut self, sec: &Section) -> Result<String> {
        if let Some(r) = &sec.src {
            if r.fingerprint == sec.props_fingerprint() {
                return Ok(r.xml.to_string());
            }
        }
        let mut s = String::from("<w:sectPr>");
        for (is_header, kind, blocks) in crate::reader::header_footer_sets(sec) {
            self.hf_counter += 1;
            let tag = if is_header { "hdr" } else { "ftr" };
            let file = format!(
                "{}bo{}.xml",
                if is_header { "header" } else { "footer" },
                self.hf_counter
            );
            let part = format!("/word/{file}");
            // The header part gets relationships of its own (pictures, links), starting
            // from those of the part it was read from so that verbatim content keeps
            // resolving its `r:id`s (ECMA-376 Part 2, §9.3 relationships are per part).
            let src_part = sec.hf_parts.part(is_header, kind);
            let inherited = src_part
                .and_then(|src| {
                    let rels = self.pkg.relationships(src).ok()?;
                    Some(
                        rels.into_iter()
                            .map(|mut r| {
                                // Internal targets made absolute (valid from any part).
                                if r.mode == TargetMode::Internal {
                                    r.target = bo_opc::resolve_target(src, &r.target);
                                }
                                r
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .unwrap_or_default();
            let main_rels = std::mem::replace(
                &mut self.rels,
                Rels {
                    part: part.clone(),
                    list: Vec::new(),
                    changed: false,
                },
            );
            self.rels.list = inherited;
            let body = self.blocks(blocks);
            let part_rels = std::mem::replace(&mut self.rels, main_rels);
            let body = if body.is_empty() {
                "<w:p/>".to_owned()
            } else {
                body
            };
            // Root start tag: the source part's (its namespace declarations serve the
            // verbatim content), completed with the ones generated content uses.
            let root = self.part_root(src_part, tag);
            let root = ignorable_ext(&root, &format!("w:{tag}"), &body);
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{root}{body}</w:{tag}>"
            );
            self.pkg.add_part(
                &part,
                if is_header { CT_HEADER } else { CT_FOOTER },
                xml.into_bytes(),
            )?;
            if !part_rels.list.is_empty() {
                self.pkg.set_relationships(&part, &part_rels.list);
            }
            let id = self.rels.id_for(
                if is_header { REL_HEADER } else { REL_FOOTER },
                &part,
                false,
            );
            let el = if is_header {
                "headerReference"
            } else {
                "footerReference"
            };
            let _ = write!(
                s,
                "<w:{el} xmlns:r=\"{R_NS}\" w:type=\"{kind}\" r:id=\"{id}\"/>"
            );
        }
        s.push_str(&sect_props_xml(sec));
        // §17.13.5.32 sectPrChange: the previous section properties (no references).
        if let Some(ch) = &sec.change {
            let old = Section {
                page: ch.page,
                columns: ch.columns.clone(),
                title_page: ch.title_page,
                break_type: ch.break_type,
                page_number_start: ch.page_number_start,
                footnote_pr: sec.footnote_pr.clone(),
                endnote_pr: sec.endnote_pr.clone(),
                ..Section::default()
            };
            let _ = write!(
                s,
                "<w:sectPrChange{}><w:sectPr>{}</w:sectPr></w:sectPrChange>",
                rev_attrs(&ch.info),
                sect_props_xml(&old)
            );
        }
        s.push_str("</w:sectPr>");
        Ok(s)
    }

    // ------------------------------------------------------------ parts

    fn write_styles(&mut self, main: &str) -> Result<()> {
        let doc = self.doc;
        if let Some(src) = &doc.source {
            if src.styles_fingerprint == crate::reader::styles_fingerprint(doc) {
                return Ok(());
            }
        }
        let existing = self.pkg.related_part(main, REL_STYLES)?;
        // Root start tag of the source part: its namespace declarations serve the
        // styles written back verbatim (ECMA-376 Part 1, §17.7.4.18 styles).
        let root = existing
            .as_deref()
            .and_then(|p| self.pkg.part(p))
            .and_then(|p| {
                let x = String::from_utf8_lossy(&p.data).into_owned();
                let at = find_element(&x, "w:styles")?;
                let end = at + x[at..].find('>')?;
                Some(x[at..end].trim_end_matches('/').to_owned() + ">")
            })
            .unwrap_or_else(|| format!("<w:styles xmlns:w=\"{W_NS}\">"));
        let mut s = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{root}<w:docDefaults><w:rPrDefault><w:rPr>{}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{}</w:pPr></w:pPrDefault></w:docDefaults>",
            ordered(RPR_ORDER, rpr_children(&doc.default_run)),
            ordered(PPR_ORDER, ppr_children(&doc.default_para))
        );
        if let Some(l) = &doc.styles.latent {
            s.push_str(&l.xml);
        }
        for st in &doc.styles.styles {
            // An unchanged style goes back as it was read (unknown content kept).
            if let Some(src) = st
                .src
                .as_ref()
                .filter(|r| r.fingerprint == st.content_fingerprint())
            {
                s.push_str(&src.xml);
                continue;
            }
            let kind = match st.kind {
                StyleKind::Paragraph => "paragraph",
                StyleKind::Character => "character",
                StyleKind::Table => "table",
                StyleKind::Numbering => "numbering",
            };
            // §17.7.4.17 CT_Style child order: name, aliases, basedOn, next, link,
            // autoRedefine, hidden, uiPriority, semiHidden, unhideWhenUsed, qFormat,
            // locked, personal…, rsid, pPr, rPr, tblPr, trPr, tcPr, tblStylePr*.
            let extra = |slot: u8| -> String {
                st.extra
                    .iter()
                    .filter(|r| style_child_slot(&r.xml) == slot)
                    .map(|r| r.xml.to_string())
                    .collect()
            };
            let _ = write!(
                s,
                "<w:style w:type=\"{kind}\"{}{} w:styleId=\"{}\"><w:name w:val=\"{}\"/>{}",
                if st.is_default {
                    " w:default=\"1\""
                } else {
                    ""
                },
                if st.custom {
                    " w:customStyle=\"1\""
                } else {
                    ""
                },
                escape(&st.id),
                escape(&st.name),
                extra(0)
            );
            if let Some(b) = &st.based_on {
                let _ = write!(s, "<w:basedOn w:val=\"{}\"/>", escape(b));
            }
            if let Some(n) = &st.next {
                let _ = write!(s, "<w:next w:val=\"{}\"/>", escape(n));
            }
            if let Some(l) = &st.linked {
                let _ = write!(s, "<w:link w:val=\"{}\"/>", escape(l));
            }
            if st.auto_redefine {
                s.push_str("<w:autoRedefine/>");
            }
            if st.hidden {
                s.push_str("<w:hidden/>");
            }
            if let Some(p) = st.ui_priority {
                let _ = write!(s, "<w:uiPriority w:val=\"{p}\"/>");
            }
            if st.semi_hidden {
                s.push_str("<w:semiHidden/>");
            }
            if st.unhide_when_used {
                s.push_str("<w:unhideWhenUsed/>");
            }
            if st.quick {
                s.push_str("<w:qFormat/>");
            }
            s.push_str(&extra(1));
            let ppr = ordered(PPR_ORDER, ppr_children(&st.ppr));
            if !ppr.is_empty() {
                let _ = write!(s, "<w:pPr>{ppr}</w:pPr>");
            }
            let rpr = ordered(RPR_ORDER, rpr_children(&st.rpr));
            if !rpr.is_empty() {
                let _ = write!(s, "<w:rPr>{rpr}</w:rPr>");
            }
            if let Some(t) = &st.tblpr {
                let _ = write!(
                    s,
                    "<w:tblPr>{}</w:tblPr>",
                    ordered(TBLPR_ORDER, tblpr_children(t))
                );
            }
            s.push_str(&table_parts_xml(st));
            s.push_str("</w:style>");
        }
        s.push_str("</w:styles>");
        let s = ignorable_ext(&s, "w:styles", &s);
        let part = existing.unwrap_or_else(|| "/word/styles.xml".into());
        self.pkg.add_part(&part, CT_STYLES, s.into_bytes())?;
        self.rels.id_for(REL_STYLES, &part, false);
        Ok(())
    }

    fn write_numbering(&mut self, main: &str) -> Result<()> {
        let doc = self.doc;
        if let Some(src) = &doc.source {
            if src.numbering_fingerprint == fingerprint(&doc.numbering) {
                return Ok(());
            }
        }
        if doc.numbering.abstracts.is_empty() && doc.numbering.nums.is_empty() {
            return Ok(());
        }
        let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W_NS}\">");
        // §17.9.20 numPicBullet: one for every picture the levels show.
        let mut bullets: Vec<&bo_model::PictureBullet> = Vec::new();
        for p in doc
            .numbering
            .abstracts
            .iter()
            .flat_map(|a| &a.levels)
            .filter_map(|l| l.picture.as_deref())
        {
            if !bullets.contains(&p) {
                let _ = write!(
                    s,
                    "<w:numPicBullet w:numPicBulletId=\"{0}\"><w:pict><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\" id=\"_x0000_i{1}\" style=\"width:{2}pt;height:{3}pt\"><v:imagedata xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rIdBullet{0}\"/></v:shape></w:pict></w:numPicBullet>",
                    bullets.len(),
                    1025 + bullets.len(),
                    p.width.to_pt(),
                    p.height.to_pt(),
                );
                bullets.push(p);
            }
        }
        for a in &doc.numbering.abstracts {
            let _ = write!(s, "<w:abstractNum w:abstractNumId=\"{}\">", a.id);
            // §17.9.27 styleLink / §17.9.21 numStyleLink stand before the levels; a list that
            // takes its levels from a numbering style writes none.
            let link = doc
                .numbering
                .style_links
                .iter()
                .find(|l| l.abstract_id == a.id);
            if let Some(l) = link {
                let el = if l.definition {
                    "styleLink"
                } else {
                    "numStyleLink"
                };
                let _ = write!(s, "<w:{el} w:val=\"{}\"/>", escape(&l.style));
            }
            let own = link.is_none_or(|l| l.definition);
            for l in a.levels.iter().filter(|_| own) {
                let _ = write!(
                    s,
                    "<w:lvl w:ilvl=\"{}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{}\"/>",
                    l.ilvl,
                    l.start,
                    escape(l.format.as_str())
                );
                if let Some(rs) = l.restart {
                    let _ = write!(s, "<w:lvlRestart w:val=\"{rs}\"/>");
                }
                // §17.9.23 pStyle (CT_Lvl order: start, numFmt, lvlRestart, pStyle, isLgl, suff, lvlText, …).
                if let Some(ps) = &l.pstyle {
                    let _ = write!(s, "<w:pStyle w:val=\"{}\"/>", escape(ps));
                }
                // §17.9.4 isLgl: legal numbering style.
                if l.is_lgl {
                    s.push_str("<w:isLgl/>");
                }
                if l.suffix != "tab" {
                    let _ = write!(s, "<w:suff w:val=\"{}\"/>", escape(&l.suffix));
                }
                let _ = write!(s, "<w:lvlText w:val=\"{}\"/>", escape(&l.text));
                // §17.9.9 lvlPicBulletId.
                if let Some(i) = l
                    .picture
                    .as_deref()
                    .and_then(|p| bullets.iter().position(|b| *b == p))
                {
                    let _ = write!(s, "<w:lvlPicBulletId w:val=\"{i}\"/>");
                }
                let _ = write!(s, "<w:lvlJc w:val=\"{}\"/>", jc(l.align));
                let ppr = ordered(PPR_ORDER, ppr_children(&l.ppr));
                if !ppr.is_empty() {
                    let _ = write!(s, "<w:pPr>{ppr}</w:pPr>");
                }
                let rpr = ordered(RPR_ORDER, rpr_children(&l.rpr));
                if !rpr.is_empty() {
                    let _ = write!(s, "<w:rPr>{rpr}</w:rPr>");
                }
                s.push_str("</w:lvl>");
            }
            s.push_str("</w:abstractNum>");
        }
        for n in &doc.numbering.nums {
            let _ = write!(
                s,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/>",
                n.id, n.abstract_id
            );
            for (l, st) in &n.start_overrides {
                let _ = write!(s, "<w:lvlOverride w:ilvl=\"{l}\"><w:startOverride w:val=\"{st}\"/></w:lvlOverride>");
            }
            s.push_str("</w:num>");
        }
        s.push_str("</w:numbering>");
        let part = self
            .pkg
            .related_part(main, REL_NUMBERING)?
            .unwrap_or_else(|| "/word/numbering.xml".into());
        if !bullets.is_empty() {
            let mut rels = self.pkg.relationships(&part)?;
            rels.retain(|r| !r.id.starts_with("rIdBullet"));
            rels.extend(bullets.iter().enumerate().map(|(i, p)| Relationship {
                id: format!("rIdBullet{i}"),
                rel_type: REL_IMAGE.into(),
                target: p.media.clone(),
                mode: TargetMode::Internal,
            }));
            self.pkg.set_relationships(&part, &rels);
        }
        self.pkg.add_part(&part, CT_NUMBERING, s.into_bytes())?;
        self.rels.id_for(REL_NUMBERING, &part, false);
        Ok(())
    }

    /// Footnote and endnote parts (§17.11.15 footnotes, §17.11.8 endnotes) of a new
    /// document, or of a read one whose notes changed (written to the existing parts).
    fn write_notes(&mut self, main: &str) -> Result<()> {
        let doc = self.doc;
        for (end, notes) in [(false, &doc.footnotes), (true, &doc.endnotes)] {
            // Without notes the part of the file keeps the separators the settings name.
            let rel = if end { REL_ENDNOTES } else { REL_FOOTNOTES };
            if notes.is_empty() && self.pkg.related_part(main, rel)?.is_none() {
                continue;
            }
            let (root, item, ct, rel, default_part) = if end {
                (
                    "endnotes",
                    "endnote",
                    CT_ENDNOTES,
                    REL_ENDNOTES,
                    "/word/endnotes.xml",
                )
            } else {
                (
                    "footnotes",
                    "footnote",
                    CT_FOOTNOTES,
                    REL_FOOTNOTES,
                    "/word/footnotes.xml",
                )
            };
            let part = self
                .pkg
                .related_part(main, rel)?
                .unwrap_or_else(|| default_part.to_owned());
            let part = part.as_str();
            self.in_endnote = end;
            let mut s = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{}",
                self.part_root(Some(part), root)
            );
            // Links and pictures of notes are relationships of the notes part (OPC §9.3).
            let note_rels = Rels {
                part: part.to_owned(),
                list: self.pkg.relationships(part)?,
                changed: false,
            };
            let main_rels = std::mem::replace(&mut self.rels, note_rels);
            // §17.11.23 separator / §17.11.1 continuationSeparator, without the spacing the
            // default style may have, as the word processor writes them.
            let own = doc.note_separator.as_ref().filter(|_| !end);
            let own = own.map(|p| ordered(PPR_ORDER, ppr_children(&p.props)));
            let tight = own.map_or_else(
                || {
                    r#"<w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>"#
                        .into()
                },
                |own| format!("<w:pPr>{own}</w:pPr>"),
            );
            let _ = write!(
                s,
                "<w:{item} w:type=\"separator\" w:id=\"-1\"><w:p>{tight}<w:r><w:separator/></w:r></w:p></w:{item}><w:{item} w:type=\"continuationSeparator\" w:id=\"0\"><w:p>{tight}<w:r><w:continuationSeparator/></w:r></w:p></w:{item}>"
            );
            let mut special = vec![-1, 0];
            // §17.18.33 continuationNotice (footnotes only in the model): the first
            // id ≥ 1 no note uses (Word files give it 1 and number notes from 2).
            if let (false, Some(blocks)) = (end, &doc.continuation_notice) {
                let id = (1..i32::MAX).find(|i| !notes.contains_key(i)).unwrap_or(1);
                special.push(id);
                let body = self.blocks(blocks);
                let _ = write!(
                    s,
                    "<w:{item} w:type=\"continuationNotice\" w:id=\"{id}\">{body}</w:{item}>"
                );
            }
            for (id, blocks) in notes {
                let body = self.blocks(blocks);
                let body = if body.is_empty() {
                    "<w:p/>".to_owned()
                } else {
                    body
                };
                let _ = write!(s, "<w:{item} w:id=\"{id}\">{body}</w:{item}>");
            }
            let _ = write!(s, "</w:{root}>");
            let note_rels = std::mem::replace(&mut self.rels, main_rels);
            if note_rels.changed {
                self.pkg.set_relationships(part, &note_rels.list);
            }
            let s = ignorable_ext(&s, &format!("w:{root}"), &s);
            self.pkg.add_part(part, ct, s.into_bytes())?;
            self.rels.id_for(rel, part, false);
            self.name_special_notes(main, item, &special)?;
        }
        self.in_endnote = false;
        Ok(())
    }

    /// Names the separators and the notice of a notes part in the settings (§17.11.9 footnote,
    /// §17.11.3 endnote: the special notes of the document). The word processor shows its own
    /// separators and no notice when they are not named there.
    fn name_special_notes(&mut self, main: &str, item: &str, ids: &[i32]) -> Result<()> {
        let part = self.pkg.related_part(main, REL_SETTINGS)?;
        let part = part.unwrap_or_else(|| "/word/settings.xml".to_owned());
        let Some(p) = self.pkg.part(&part) else {
            return Ok(());
        };
        let xml = String::from_utf8_lossy(&p.data);
        let mut names = String::new();
        for id in ids {
            let _ = write!(names, "<w:{item} w:id=\"{id}\"/>");
        }
        let s = with_special_notes(&xml, item, &names);
        self.pkg.put_part(&part, s.into_bytes());
        Ok(())
    }

    /// Comments (ECMA-376 Part 1, §17.13.4.6 `comments.xml`) and their threading
    /// extension ([MS-DOCX] §2.5.2 `commentsExtended.xml`, `commentsIds.xml`).
    /// Parts of an unchanged source are kept verbatim.
    fn write_comments(&mut self, main: &str) -> Result<()> {
        let doc = self.doc;
        match &doc.source {
            Some(src) if src.comments_fingerprint == fingerprint(&doc.comments) => return Ok(()),
            None if doc.comments.is_empty() => return Ok(()),
            _ => {}
        }
        let root = doc
            .source
            .as_ref()
            .and_then(|s| s.comments_root.clone())
            .unwrap_or_else(|| {
                format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:comments xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"{WP_NS}\" xmlns:a=\"{A_NS}\" xmlns:pic=\"{PIC_NS}\">")
            });
        let root = with_namespace(&root, "w14", W14_NS);
        let mut s = root;
        let part = self
            .pkg
            .related_part(main, crate::reader::REL_COMMENTS)?
            .unwrap_or_else(|| "/word/comments.xml".into());
        // Hyperlinks (mentions) and pictures of comments are relationships of the
        // comments part (OPC §9.3), not of the main document.
        let comment_rels = Rels {
            part: part.clone(),
            list: self.pkg.relationships(&part)?,
            changed: false,
        };
        let main_rels = std::mem::replace(&mut self.rels, comment_rels);
        for c in &doc.comments {
            let _ = write!(
                s,
                "<w:comment w:id=\"{}\" w:author=\"{}\"",
                c.id,
                escape(&c.author)
            );
            if let Some(d) = &c.date {
                let _ = write!(s, " w:date=\"{}\"", escape(d));
            }
            if let Some(i) = &c.initials {
                let _ = write!(s, " w:initials=\"{}\"", escape(i));
            }
            s.push('>');
            let last = c
                .blocks
                .iter()
                .rposition(|b| matches!(b, Block::Paragraph(_)));
            let mut cc_depth = 0;
            for (i, b) in c.blocks.iter().enumerate() {
                open_block_controls(&mut s, &c.blocks[i..], &mut cc_depth);
                let xml = self.block(b);
                match (&c.para_id, Some(i) == last) {
                    (Some(pid), true) => s.push_str(&with_para_id(&xml, pid)),
                    _ => s.push_str(&xml),
                }
                close_block_controls(&mut s, b, &mut cc_depth);
            }
            close_all_block_controls(&mut s, &mut cc_depth);
            if last.is_none() {
                match &c.para_id {
                    Some(pid) => {
                        let _ = write!(s, "<w:p w14:paraId=\"{pid}\"/>");
                    }
                    None => s.push_str("<w:p/>"),
                }
            }
            s.push_str("</w:comment>");
        }
        s.push_str("</w:comments>");
        let comment_rels = std::mem::replace(&mut self.rels, main_rels);
        if comment_rels.changed {
            self.pkg.set_relationships(&part, &comment_rels.list);
        }
        self.pkg.add_part(&part, CT_COMMENTS, s.into_bytes())?;
        self.rels.id_for(crate::reader::REL_COMMENTS, &part, false);
        self.write_people_and_tasks(main)?;

        // [MS-DOCX] §2.5.2 commentsEx: one entry per comment with a paraId.
        let mut ext = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w15:commentsEx xmlns:w15=\"{W15_NS}\" xmlns:mc=\"{MC_NS}\" mc:Ignorable=\"w15\">");
        let mut any = false;
        for c in &doc.comments {
            let Some(pid) = &c.para_id else { continue };
            any = true;
            let _ = write!(ext, "<w15:commentEx w15:paraId=\"{}\"", escape(pid));
            if let Some(parent) = &c.parent_para_id {
                let _ = write!(ext, " w15:paraIdParent=\"{}\"", escape(parent));
            }
            let _ = write!(ext, " w15:done=\"{}\"/>", u8::from(c.done));
        }
        ext.push_str("</w15:commentsEx>");
        let has_ext = self
            .pkg
            .related_part(main, crate::reader::REL_COMMENTS_EXT)?;
        if any || has_ext.is_some() {
            let part = has_ext.unwrap_or_else(|| "/word/commentsExtended.xml".into());
            self.pkg
                .add_part(&part, CT_COMMENTS_EXT, ext.into_bytes())?;
            self.rels
                .id_for(crate::reader::REL_COMMENTS_EXT, &part, false);
        }
        // commentsIds is written when the source had one or durable ids are known.
        let ids_part = self
            .pkg
            .related_part(main, crate::reader::REL_COMMENTS_IDS)?
            .or_else(|| {
                doc.comments
                    .iter()
                    .any(|c| c.durable_id.is_some())
                    .then(|| "/word/commentsIds.xml".to_owned())
            });
        if let Some(part) = ids_part {
            let mut ids = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w16cid:commentsIds xmlns:w16cid=\"{W16CID_NS}\" xmlns:mc=\"{MC_NS}\" mc:Ignorable=\"w16cid\">");
            for c in &doc.comments {
                let Some(pid) = &c.para_id else { continue };
                let durable = c
                    .durable_id
                    .clone()
                    .unwrap_or_else(|| format!("{:08X}", fingerprint(&(pid, c.id)) & 0x7FFF_FFFF));
                let _ = write!(
                    ids,
                    "<w16cid:commentId w16cid:paraId=\"{}\" w16cid:durableId=\"{}\"/>",
                    escape(pid),
                    escape(&durable)
                );
            }
            ids.push_str("</w16cid:commentsIds>");
            self.pkg
                .add_part(&part, CT_COMMENTS_IDS, ids.into_bytes())?;
            self.rels
                .id_for(crate::reader::REL_COMMENTS_IDS, &part, false);
        }
        Ok(())
    }

    /// Round 22: the style shortcut keys of the document ([MS-DOCX] keymap customizations
    /// part). A part read from the file stays as it is while its keys are unchanged.
    fn write_keymap(&mut self, main: &str) -> Result<()> {
        use crate::keymap::{read, write, CT_KEYMAP, REL_KEYMAP};
        let keys = &self.doc.design.key_map;
        let part = self.pkg.related_part(main, REL_KEYMAP)?;
        let existing = part
            .as_ref()
            .and_then(|p| self.pkg.part(p))
            .map(|p| read(&p.data))
            .unwrap_or_default();
        if existing == *keys {
            return Ok(());
        }
        let name = part.unwrap_or_else(|| "/word/customizations.xml".into());
        if keys.is_empty() {
            self.pkg.remove_part(&name);
            let before = self.rels.list.len();
            self.rels.list.retain(|r| r.rel_type != REL_KEYMAP);
            self.rels.changed |= self.rels.list.len() != before;
            return Ok(());
        }
        self.pkg
            .add_part(&name, CT_KEYMAP, write(keys).into_bytes())?;
        self.rels.id_for(REL_KEYMAP, &name, false);
        Ok(())
    }

    /// [MS-DOCX] people part extended with newly mentioned persons, and the
    /// BlueOffice comment tasks part (see `crate::mentions`).
    fn write_people_and_tasks(&mut self, main: &str) -> Result<()> {
        use crate::mentions::{people_xml, tasks_xml, CT_PEOPLE, CT_TASKS, REL_PEOPLE, REL_TASKS};
        let comments = &self.doc.comments;
        let mut persons = crate::mentions::mentioned(comments);
        for t in comments.iter().filter_map(|c| c.task.as_ref()) {
            if !persons.iter().any(|p| p.name == t.assignee.name) {
                persons.push(t.assignee.clone());
            }
        }
        let people_part = self.pkg.related_part(main, REL_PEOPLE)?;
        let existing = people_part
            .as_ref()
            .and_then(|p| self.pkg.part(p))
            .map(|p| String::from_utf8_lossy(&p.data).into_owned());
        if let Some(xml) = people_xml(existing.as_deref(), &persons) {
            let part = people_part.unwrap_or_else(|| "/word/people.xml".into());
            self.pkg.add_part(&part, CT_PEOPLE, xml.into_bytes())?;
            self.rels.id_for(REL_PEOPLE, &part, false);
        }
        let tasks_part = self.pkg.related_part(main, REL_TASKS)?;
        match (tasks_xml(comments), tasks_part) {
            (Some(xml), part) => {
                let part = part.unwrap_or_else(|| "/word/blueoffice/commentTasks.xml".into());
                self.pkg.add_part(&part, CT_TASKS, xml.into_bytes())?;
                self.rels.id_for(REL_TASKS, &part, false);
            }
            (None, Some(part)) => {
                // Every task is gone: drop the part and its relationship.
                self.pkg.remove_part(&part);
                let before = self.rels.list.len();
                self.rels.list.retain(|r| r.rel_type != REL_TASKS);
                self.rels.changed |= self.rels.list.len() != before;
            }
            (None, None) => {}
        }
        Ok(())
    }

    /// Set or remove `w:evenAndOddHeaders` (§17.15.1.35) in the settings part of a read
    /// document, keeping everything else; the element goes before the first sibling
    /// that follows it in CT_Settings (§17.15.1.78).
    fn patch_settings(&mut self, main: &str) -> Result<()> {
        let Some(part) = self.pkg.related_part(main, REL_SETTINGS)? else {
            return self.write_settings(main);
        };
        let Some(xml) = self
            .pkg
            .part(&part)
            .map(|p| String::from_utf8_lossy(&p.data).into_owned())
        else {
            return self.write_settings(main);
        };
        let src = self.doc.source.as_ref();
        let mut s = xml.clone();
        // §17.15.1.32 displayBackgroundShape, re-placed only when it changed.
        if src
            .is_none_or(|p| p.display_background_shape != self.doc.design.display_background_shape)
        {
            s = remove_empty_element(&s, "w:displayBackgroundShape");
            if self.doc.design.display_background_shape {
                // CT_Settings: displayBackgroundShape follows doNotDisplayPageBoundaries and
                // precedes printPostScriptOverText … defaultTabStop … (§17.15.1.78).
                s = insert_setting(&s, "<w:displayBackgroundShape/>", SETTINGS_AFTER_BG);
            }
        }
        // §17.15.1.18 / §17.15.1.19 bordersDoNotSurroundHeader / Footer, in CT_Settings
        // order (both follow alignBordersAndEdges and precede gutterAtTop).
        let surround = (
            self.doc.design.borders_do_not_surround_header,
            self.doc.design.borders_do_not_surround_footer,
        );
        if src.is_none_or(|p| p.borders_do_not_surround != surround) {
            s = remove_empty_element(&s, "w:bordersDoNotSurroundHeader");
            s = remove_empty_element(&s, "w:bordersDoNotSurroundFooter");
            let after_footer = settings_after("bordersDoNotSurroundFooter");
            if surround.1 {
                s = insert_setting(&s, "<w:bordersDoNotSurroundFooter/>", after_footer);
            }
            if surround.0 {
                s = insert_setting(
                    &s,
                    "<w:bordersDoNotSurroundHeader/>",
                    settings_after("bordersDoNotSurroundHeader"),
                );
            }
        }
        // §17.15.1 doNotShadeFormData at its CT_Settings place.
        let plain_forms = self.doc.design.do_not_shade_form_data;
        if src.is_none_or(|p| p.do_not_shade_form_data != plain_forms) {
            s = remove_empty_element(&s, "w:doNotShadeFormData");
            if plain_forms {
                let after = settings_after_even_odd("doNotShadeFormData");
                s = insert_setting(&s, "<w:doNotShadeFormData/>", after);
            }
        }
        // §22.1.2.62 mathPr at its CT_Settings place.
        if src.is_none_or(|p| p.math != self.doc.design.math) {
            s = remove_empty_element(&s, "m:mathPr");
            let after = settings_after_even_odd("mathPr");
            s = insert_setting(&s, &math_settings_xml(&self.doc.design.math), after);
        }
        // §17.14.20 mailMerge at its CT_Settings place; the data source of the file stays.
        let kind = self.doc.design.merge_kind;
        if src.is_none_or(|p| p.merge_kind != kind) {
            s = with_merge_kind(&s, kind);
        }
        // Page Setup › Multiple pages (§17.15.1.57 mirrorMargins, §17.15.1.49 gutterAtTop,
        // §17.15.1.13 bookFoldPrinting, §17.15.1.65 printTwoOnOne), each at its CT_Settings
        // place (§17.15.1.78).
        if src.is_none_or(|p| p.pages != self.doc.pages) {
            let pg = self.doc.pages;
            for (tag, on, after) in [
                (
                    "mirrorMargins",
                    pg.mirror_margins,
                    settings_after("mirrorMargins"),
                ),
                (
                    "gutterAtTop",
                    pg.gutter_at_top,
                    settings_after("gutterAtTop"),
                ),
                (
                    "bookFoldPrinting",
                    pg.book_fold,
                    settings_after_even_odd("bookFoldPrinting"),
                ),
                (
                    "printTwoOnOne",
                    pg.two_on_one,
                    settings_after_even_odd("printTwoOnOne"),
                ),
            ] {
                s = remove_empty_element(&s, &format!("w:{tag}"));
                if on {
                    s = insert_setting(&s, &format!("<w:{tag}/>"), after);
                }
            }
        }
        // §17.15.1.89 trackRevisions: after revisionView, before doNotTrackMoves …
        // documentProtection … in CT_Settings (§17.15.1.78).
        if src.is_none_or(|p| p.track_revisions != self.doc.track_revisions) {
            s = remove_empty_element(&s, "w:trackRevisions");
            if self.doc.track_revisions {
                const AFTER_TRACK: &[&str] = &[
                    "doNotTrackMoves",
                    "doNotTrackFormatting",
                    "documentProtection",
                    "autoFormatOverride",
                    "styleLockTheme",
                    "styleLockQFSet",
                    "defaultTabStop",
                    "autoHyphenation",
                    "consecutiveHyphenLimit",
                    "hyphenationZone",
                    "doNotHyphenateCaps",
                    "showEnvelope",
                    "summaryLength",
                    "clickAndTypeStyle",
                    "defaultTableStyle",
                    "evenAndOddHeaders",
                ];
                let at = AFTER_TRACK
                    .iter()
                    .chain(SETTINGS_AFTER_EVEN_ODD)
                    .filter_map(|n| find_element(&s, &format!("w:{n}")))
                    .min()
                    .or_else(|| s.rfind("</w:settings>"));
                if let Some(at) = at {
                    s.insert_str(at, "<w:trackRevisions/>");
                }
            }
        }
        // §17.15.1.29 documentProtection: before autoFormatOverride … defaultTabStop … in
        // CT_Settings (§17.15.1.78).
        if src.is_none_or(|p| p.protection != self.doc.protection) {
            s = remove_empty_element(&s, "w:documentProtection");
            if let Some(p) = &self.doc.protection {
                const AFTER_PROTECTION: &[&str] = &[
                    "autoFormatOverride",
                    "styleLockTheme",
                    "styleLockQFSet",
                    "defaultTabStop",
                    "autoHyphenation",
                    "consecutiveHyphenLimit",
                    "hyphenationZone",
                    "doNotHyphenateCaps",
                    "showEnvelope",
                    "summaryLength",
                    "clickAndTypeStyle",
                    "defaultTableStyle",
                    "evenAndOddHeaders",
                ];
                let at = AFTER_PROTECTION
                    .iter()
                    .chain(SETTINGS_AFTER_EVEN_ODD)
                    .filter_map(|n| find_element(&s, &format!("w:{n}")))
                    .min()
                    .or_else(|| s.rfind("</w:settings>"));
                if let Some(at) = at {
                    s.insert_str(at, &crate::forms::protection_xml(p));
                }
            }
        }
        if src.is_none_or(|p| p.even_and_odd_headers != self.doc.even_and_odd_headers) {
            s = remove_empty_element(&s, "w:evenAndOddHeaders");
        }
        if self.doc.even_and_odd_headers
            && src.is_none_or(|p| p.even_and_odd_headers != self.doc.even_and_odd_headers)
        {
            const AFTER: &[&str] = SETTINGS_AFTER_EVEN_ODD;
            let at = AFTER
                .iter()
                .filter_map(|n| find_element(&s, &format!("w:{n}")))
                .min()
                .or_else(|| s.rfind("</w:settings>"));
            if let Some(at) = at {
                s.insert_str(at, "<w:evenAndOddHeaders/>");
            }
        }
        // §17.15.1.25 defaultTabStop: before the hyphenation settings in CT_Settings.
        if src.is_none_or(|p| p.default_tab_stop != self.doc.default_tab_stop) {
            s = remove_empty_element(&s, "w:defaultTabStop");
            if let Some(t) = self.doc.default_tab_stop {
                const AFTER_TAB_STOP: &[&str] = &[
                    "autoHyphenation",
                    "consecutiveHyphenLimit",
                    "hyphenationZone",
                    "doNotHyphenateCaps",
                ];
                let at = AFTER_TAB_STOP
                    .iter()
                    .chain(AFTER_HYPHENATION)
                    .filter_map(|n| find_element(&s, &format!("w:{n}")))
                    .min()
                    .or_else(|| s.rfind("</w:settings>"));
                if let Some(at) = at {
                    s.insert_str(at, &format!("<w:defaultTabStop w:val=\"{}\"/>", t.0));
                }
            }
        }
        for tag in [
            "w:autoHyphenation",
            "w:consecutiveHyphenLimit",
            "w:hyphenationZone",
            "w:doNotHyphenateCaps",
        ] {
            s = remove_empty_element(&s, tag);
        }
        let hy = hyphenation_xml(&self.doc.hyphenation);
        if !hy.is_empty() {
            let at = AFTER_HYPHENATION
                .iter()
                .filter_map(|n| find_element(&s, &format!("w:{n}")))
                .min()
                .or_else(|| s.rfind("</w:settings>"));
            if let Some(at) = at {
                s.insert_str(at, &hy);
            }
        }
        self.pkg.put_part(&part, s.into_bytes());
        Ok(())
    }

    /// A theme authored by BlueOffice (ECMA-376 Part 1, §14.2.7 theme part; DrawingML
    /// §20.1.6.9 theme) replaces the source's theme part, or is added as
    /// `word/theme/theme1.xml`; without one the source part is kept.
    fn write_theme(&mut self, main: &str) -> Result<()> {
        const REL_THEME: &str =
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
        const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
        let xml = match self.doc.design.theme_xml.clone() {
            Some(x) => x,
            // A new package (no source part to keep) of a document read with a theme: its
            // font scheme and colours go into a theme of their own, so that headings in
            // `+mj-lt` and themed colours keep resolving when the file is opened again.
            None if self.doc.source.is_none()
                && (self.doc.theme_fonts != bo_model::ThemeFonts::default()
                    || !self.doc.design.theme_colors.is_empty()) =>
            {
                model_theme_xml(&self.doc.theme_fonts, &self.doc.design.theme_colors).into()
            }
            // Theme colours chosen in a document without a theme: the default one they were
            // taken from goes along.
            None if self.pkg.related_part(main, REL_THEME)?.is_none()
                && self.new_theme_colors(main)? =>
            {
                let mut fonts = self.doc.theme_fonts.clone();
                let normal = self.doc.style("Normal").and_then(|s| s.rpr.font.clone());
                let font = normal
                    .or_else(|| self.doc.default_run.font.clone())
                    .unwrap_or_else(|| "Times New Roman".to_owned());
                for f in [&mut fonts.major_latin, &mut fonts.minor_latin] {
                    if f.is_empty() {
                        f.clone_from(&font);
                    }
                }
                model_theme_xml(&fonts, &self.doc.theme_slots()).into()
            }
            // Only the look of new shapes changed: the source's theme with it.
            None => {
                let part = self.pkg.related_part(main, REL_THEME)?;
                let own = part.and_then(|n| self.pkg.part(&n));
                let set = &self.doc.design.shape_defaults;
                match own {
                    Some(p) => match crate::shape_defaults::with(&p.data, set) {
                        Some(x) => x.into(),
                        None => return Ok(()),
                    },
                    None if set.is_empty() => return Ok(()),
                    None => model_theme_xml(&self.doc.theme_fonts, &self.doc.theme_slots()).into(),
                }
            }
        };
        let xml = crate::shape_defaults::with(xml.as_bytes(), &self.doc.design.shape_defaults)
            .map_or(xml, Into::into);
        let existing = if self.doc.source.is_some() {
            self.pkg.related_part(main, REL_THEME)?
        } else {
            None
        };
        if let Some(part) = existing {
            self.pkg.put_part(&part, xml.as_bytes().to_vec());
            return Ok(());
        }
        let mut part = "/word/theme/theme1.xml".to_owned();
        let mut n = 1;
        while self.pkg.part(&part).is_some() {
            n += 1;
            part = format!("/word/theme/theme{n}.xml");
        }
        self.pkg
            .add_part(&part, CT_THEME, xml.as_bytes().to_vec())?;
        self.rels.id_for(REL_THEME, &part, false);
        Ok(())
    }

    /// The written parts refer to theme colours and those of the source did not.
    fn new_theme_colors(&self, main: &str) -> Result<bool> {
        let themed = |pkg: &Package| {
            pkg.parts().iter().any(|p| {
                p.name
                    .starts_with(main.rsplit_once('/').map_or("", |(d, _)| d))
                    && [b" w:themeColor=".as_slice(), b" w:themeFill="]
                        .iter()
                        .any(|n| p.data.windows(n.len()).any(|w| w == *n))
            })
        };
        if !themed(&self.pkg) {
            return Ok(false);
        }
        // Colours that came from another theme keep the colour stored with them.
        if !self.doc.clone().themed_colors_fit() {
            return Ok(false);
        }
        Ok(match &self.doc.source {
            Some(src) => !themed(&Package::read(&src.bytes, &Limits::default())?),
            None => true,
        })
    }

    fn write_settings(&mut self, _main: &str) -> Result<()> {
        let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W_NS}\">");
        // §17.15.1.32 displayBackgroundShape (before documentProtection and defaultTabStop).
        if self.doc.design.display_background_shape {
            s.push_str("<w:displayBackgroundShape/>");
        }
        // §17.15.1.57 mirrorMargins precedes bordersDoNotSurroundHeader.
        if self.doc.pages.mirror_margins {
            s.push_str("<w:mirrorMargins/>");
        }
        // §17.15.1.18 / §17.15.1.19, between displayBackgroundShape and trackRevisions.
        if self.doc.design.borders_do_not_surround_header {
            s.push_str("<w:bordersDoNotSurroundHeader/>");
        }
        if self.doc.design.borders_do_not_surround_footer {
            s.push_str("<w:bordersDoNotSurroundFooter/>");
        }
        // §17.15.1.49 gutterAtTop follows them.
        if self.doc.pages.gutter_at_top {
            s.push_str("<w:gutterAtTop/>");
        }
        // §17.14.20 mailMerge precedes trackRevisions.
        if let Some(k) = self.doc.design.merge_kind {
            s.push_str(&merge_xml(k));
        }
        // §17.15.1.89 trackRevisions precedes documentProtection.
        if self.doc.track_revisions {
            s.push_str("<w:trackRevisions/>");
        }
        // §17.15.1.29 documentProtection precedes defaultTabStop.
        if let Some(p) = &self.doc.protection {
            s.push_str(&crate::forms::protection_xml(p));
        }
        // CT_Settings order (§17.15.1.78): defaultTabStop precedes evenAndOddHeaders.
        // §17.15.1.25 defaultTabStop (omitted ⇒ 720).
        if let Some(t) = self.doc.default_tab_stop {
            let _ = write!(s, "<w:defaultTabStop w:val=\"{}\"/>", t.0);
        }
        s.push_str(&hyphenation_xml(&self.doc.hyphenation));
        if self.doc.even_and_odd_headers {
            s.push_str("<w:evenAndOddHeaders/>");
        }
        // §17.15.1.13 bookFoldPrinting, §17.15.1.65 printTwoOnOne (after evenAndOddHeaders).
        if self.doc.pages.book_fold {
            s.push_str("<w:bookFoldPrinting/>");
        }
        // §17.15.1 doNotShadeFormData, between bookFoldPrintingSheets and printTwoOnOne.
        if self.doc.design.do_not_shade_form_data {
            s.push_str("<w:doNotShadeFormData/>");
        }
        if self.doc.pages.two_on_one {
            s.push_str("<w:printTwoOnOne/>");
        }
        // §17.11.11 footnotePr / §17.11.4 endnotePr (document-wide), before compat.
        s.push_str(&note_pr_xml("footnotePr", &self.doc.footnote_pr));
        s.push_str(&note_pr_xml("endnotePr", &self.doc.endnote_pr));
        // [MS-DOCX] §2.3.1 compatSetting compatibilityMode: a new document is 15; a read
        // file keeps its own mode (none named: no compat element, laid out as older files).
        // §17.15.3 doNotExpandShiftReturn comes before the compatSetting elements.
        let mut options = String::new();
        for name in &self.doc.compat_options {
            let _ = write!(options, "<w:{name}/>");
        }
        if options.is_empty() && self.doc.do_not_expand_shift_return {
            options.push_str("<w:doNotExpandShiftReturn/>");
        }
        match self.doc.compat_mode {
            Some(0) if options.is_empty() => {}
            Some(0) => {
                let _ = write!(s, "<w:compat>{options}</w:compat>");
            }
            mode => {
                let _ = write!(s, "<w:compat>{options}<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"{}\"/></w:compat>", mode.unwrap_or(15));
            }
        }
        if !self.doc.design.math.is_default() {
            s.push_str(&math_settings_xml(&self.doc.design.math));
        }
        s.push_str("</w:settings>");
        self.pkg
            .add_part("/word/settings.xml", CT_SETTINGS, s.into_bytes())?;
        self.rels.id_for(REL_SETTINGS, "/word/settings.xml", false);
        Ok(())
    }

    fn write_media(&mut self) -> Result<()> {
        self.drop_removed_ink();
        let mut ct = self.pkg.content_types()?;
        // Chart parts BlueOffice wrote (§21.2.2.29 chartSpace, [MS-ODRAWXML] chartex) with their
        // content types and the relationship to the embedded workbook (§21.2.2.63 externalData,
        // §15.2.11 package); chart parts no frame shows any more are left out.
        for name in &self.chart_media {
            let Some(data) = self.doc.media.get(name) else {
                continue;
            };
            if self.pkg.part(name).is_some() {
                continue;
            }
            self.pkg.put_part(name, data.as_ref().clone());
            ct.set_override(
                name,
                if bo_model::chart_part::is_chartex_xml(data) {
                    bo_model::chart_part::CT_CHARTEX
                } else {
                    bo_model::chart_part::CT_CHART
                },
            );
            chart_rels(&self.doc.media, &mut self.pkg, &mut ct, name, 0);
        }
        // Ink parts of the ink frames written anew ([MS-ODRAWXML] §2.1.4); others are left out,
        // and so are the content types of the parts just dropped.
        ct.overrides
            .retain(|(n, _)| !bo_model::ink::is_ink_name(n) || self.pkg.part(n).is_some());
        for (name, data) in &self.ink_parts {
            if self.pkg.part(name).is_none() {
                self.pkg.put_part(name, data.as_ref().clone());
                ct.set_override(name, bo_drawingml::ink::CONTENT_TYPE);
            }
        }
        // Parts of new / edited SmartArt (§21.4) with their content types; diagram parts of the
        // media that no frame shows any more are left out.
        for (name, data) in &self.diagram_parts {
            if self.pkg.part(name).is_none() {
                self.pkg.put_part(name, data.clone());
                if let Some((k, _, _)) = bo_model::diagram::split_name(name) {
                    ct.set_override(name, &k.content_type());
                }
            }
        }
        for (name, data) in &self.doc.media {
            // Chart parts (and their workbooks) of no written frame are not BlueOffice's to add.
            let chart_owner = if name.to_ascii_lowercase().ends_with(".xlsx") {
                self.doc
                    .media
                    .keys()
                    .find(|c| {
                        bo_model::chart_part::is_chart_name(c)
                            && bo_model::chart_part::workbook_of(c) == *name
                    })
                    .cloned()
            } else {
                None
            };
            let unshown_chart = |n: &String| {
                bo_model::chart_part::is_chart_name(n)
                    && self.pkg.part(n).is_none()
                    && !self.chart_media.contains(n)
            };
            // Relationships parts kept as media belong to diagram parts and are written with them.
            // A shape group's tree is written as a `wpg:wgp`, not as a part.
            if name.contains("/_rels/")
                || (is_chart_child(name) && self.pkg.part(name).is_none())
                || bo_model::diagram::is_group_name(name)
                || self.diagram_parts.contains_key(name)
                || self.chart_media.contains(name)
                || bo_model::ink::is_ink_name(name)
                || unshown_chart(name)
                || chart_owner.as_ref().is_some_and(unshown_chart)
                || (name.contains("/diagrams/")
                    && bo_model::diagram::split_name(name).is_some()
                    && !self.picture_media.contains(name))
            {
                continue;
            }
            let part = if chart_owner.is_some() {
                book_part(name, data)
            } else {
                name.clone()
            };
            let name = &part;
            // A re-embedded object (CORE-EMBED-001) replaces its part; other parts of
            // the source stay (e.g. a SmartArt drawing part whose rendering lives here).
            let reembedded = name.starts_with("/word/embeddings/")
                && self.pkg.part(name).is_some_and(|p| p.data != **data);
            if self.pkg.part(name).is_none() || reembedded {
                self.pkg.put_part(name, data.as_ref().clone());
            }
            let ext = name
                .rsplit_once('.')
                .map(|(_, e)| e.to_ascii_lowercase())
                .unwrap_or_default();
            let mime = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                "tif" | "tiff" => "image/tiff",
                "emf" => "image/x-emf",
                "wmf" => "image/x-wmf",
                "svg" => "image/svg+xml",
                // [MS-ODRAWXML] HD Photo original of an artistic effect.
                "wdp" | "jxr" | "hdp" => "image/vnd.ms-photo",
                // Embedded objects (§15.2.11 package, §15.2.15 oleObject).
                "xlsx" => bo_model::ole::CT_XLSX,
                "bin" => bo_model::ole::CT_OLE_BIN,
                e if embedded_type(e).is_some() => embedded_type(e).unwrap_or_default(),
                _ => "application/octet-stream",
            };
            if ct.get(name).is_none() && !ext.is_empty() {
                ct.defaults.push((ext, mime.into()));
            }
        }
        self.pkg.set_content_types(&ct);
        Ok(())
    }

    /// Ink of the source package that was erased or edited is left out together with the main
    /// part's relationships to it, before what replaces it is written, unless the written main
    /// part or another part still refers to it. Other content: [`bo_opc::links`].
    fn drop_removed_ink(&mut self) {
        if self.doc.source.is_none() {
            return;
        }
        let gone: Vec<String> = self
            .pkg
            .parts()
            .iter()
            .map(|p| p.name.clone())
            .filter(|n| bo_model::ink::is_ink_name(n) && !self.ink_parts.contains_key(n))
            .collect();
        for name in gone {
            let other = self
                .pkg
                .parts()
                .iter()
                .filter(|p| p.name.ends_with(".rels") && !p.name.ends_with("document.xml.rels"))
                .any(|p| {
                    let file = name.rsplit('/').next().unwrap_or(&name);
                    std::str::from_utf8(&p.data).is_ok_and(|t| t.contains(file))
                });
            let main = self.rels.part.clone();
            // Still used by the written main part (e.g. a VML picture kept verbatim).
            let text = self
                .pkg
                .part(&main)
                .map(|p| String::from_utf8_lossy(&p.data).into_owned())
                .unwrap_or_default();
            let used = self.rels.list.iter().any(|r| {
                r.mode == TargetMode::Internal
                    && bo_opc::resolve_target(&main, &r.target) == name
                    && text.contains(&format!("\"{}\"", r.id))
            });
            if other || used {
                continue;
            }
            let before = self.rels.list.len();
            self.rels.list.retain(|r| {
                r.mode == TargetMode::External || bo_opc::resolve_target(&main, &r.target) != name
            });
            if self.rels.list.len() != before {
                self.rels.changed = true;
            }
            self.pkg.remove_part(&name);
        }
    }
}

// ---------------------------------------------------------------- property serialization

/// The main part's text before the body with its §17.2.1 background (the page
/// colour, first child of `w:document`) replaced by `color` (`None` removes it).
fn with_background(
    prefix: &str,
    color: Option<bo_model::Color>,
    theme: Option<&bo_model::ThemeColorRef>,
) -> String {
    let mut s = remove_empty_element(prefix, "w:background");
    if let (Some(c), Some(at)) = (color, find_element(&s, "w:body")) {
        let theme = theme_attrs(THEME_COLOR, theme);
        s.insert_str(
            at,
            &format!("<w:background w:color=\"{}\"{theme}/>", c.to_hex()),
        );
    }
    s
}

/// The parts of a table style (`w:trPr`, `w:tcPr`, §17.7.6.6 `w:tblStylePr`): those not changed
/// since they were read verbatim, the others from the model with what it does not hold.
fn table_parts_xml(st: &bo_model::Style) -> String {
    let mut parts = st.table_parts.iter();
    let mut out = String::new();
    for raw in st.extra.iter().filter(|r| style_child_slot(&r.xml) == 2) {
        let read = if raw_local_name(&raw.xml) == "trPr" {
            None
        } else {
            crate::reader::reread_table_part(&raw.xml)
        };
        // The reader keeps one part per element, in order.
        let Some(((was, others), now)) = read.and_then(|r| Some((r, parts.next()?))) else {
            out.push_str(&raw.xml);
            continue;
        };
        if was == *now {
            out.push_str(&raw.xml);
        } else if raw_local_name(&raw.xml) == "tcPr" {
            // Text formatting of the whole table is the style's own.
            let tcpr = ordered(TCPR_ORDER, tcpr_items(&now.cell));
            let _ = write!(out, "<w:tcPr>{tcpr}</w:tcPr>");
        } else {
            out.push_str(&table_part_xml(now, others));
        }
    }
    // Parts added since.
    for p in parts {
        out.push_str(&table_part_xml(p, Vec::new()));
    }
    out
}

/// CT_TblStylePr: pPr, rPr, tblPr, trPr, tcPr.
fn table_part_xml(
    p: &bo_model::table_style::TablePart,
    mut items: Vec<(String, String)>,
) -> String {
    for (n, x) in [
        ("pPr", ordered(PPR_ORDER, ppr_children(&p.ppr))),
        ("rPr", ordered(RPR_ORDER, rpr_children(&p.rpr))),
        ("tcPr", ordered(TCPR_ORDER, tcpr_items(&p.cell))),
    ] {
        if !x.is_empty() {
            items.push((n.into(), format!("<w:{n}>{x}</w:{n}>")));
        }
    }
    format!(
        "<w:tblStylePr w:type=\"{}\">{}</w:tblStylePr>",
        p.kind.as_str(),
        ordered(&["pPr", "rPr", "tblPr", "trPr", "tcPr"], items)
    )
}

/// Where an unmodelled `w:style` child goes (§17.7.4.17 CT_Style order): 0 right after
/// `w:name` (`w:aliases`), 2 after `w:tblPr` (`w:trPr`, `w:tcPr`, `w:tblStylePr`),
/// 1 before `w:pPr` (`w:locked`, `w:personal*`, `w:rsid`, anything else).
fn style_child_slot(xml: &str) -> u8 {
    let n = xml.trim_start_matches('<');
    let n = n.split([' ', '/', '>']).next().unwrap_or("");
    match n.rsplit(':').next().unwrap_or(n) {
        "aliases" => 0,
        "trPr" | "tcPr" | "tblStylePr" => 2,
        _ => 1,
    }
}

/// Content types of embedded files (Part 1, §15.2.11: any package) other than workbooks.
fn embedded_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "sldx" => "application/vnd.openxmlformats-officedocument.presentationml.slide",
        "xlsm" => "application/vnd.ms-excel.sheet.macroEnabled.12",
        "xlsb" => "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
        "docm" => "application/vnd.ms-word.document.macroEnabled.12",
        "pptm" => "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
        "sldm" => "application/vnd.ms-powerpoint.slide.macroEnabled.12",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "webp" => "image/webp",
        _ => return None,
    })
}

/// A part only a chart uses: its drawing or the theme it overrides (a copied chart brings them).
fn is_chart_child(name: &str) -> bool {
    name.ends_with(".xml")
        && (name.starts_with("/word/drawings/") || name.starts_with("/word/theme/"))
}

/// The part of the workbook of a chart, kept as `name` (`.xlsx`): one with macros or a binary one
/// has the extension of its kind, or Office does not open it.
fn book_part(name: &str, data: &[u8]) -> String {
    match (name.strip_suffix(".xlsx"), bo_opc::embedded_book(data)) {
        (Some(stem), bo_opc::EmbeddedBook::Known(ext)) => format!("{stem}.{ext}"),
        _ => name.to_owned(),
    }
}

/// The relationships of part `name` of a chart BlueOffice writes, with the parts they lead to:
/// those kept with it (a copied chart brings its style, colours and drawing), else the workbook
/// (§21.2.2.63 externalData, §15.2.11 package).
fn chart_rels(
    media: &std::collections::BTreeMap<String, std::sync::Arc<Vec<u8>>>,
    pkg: &mut Package,
    ct: &mut bo_opc::ContentTypes,
    name: &str,
    depth: usize,
) {
    use bo_model::chart_part::{is_chart_name, workbook_of, WORKBOOK_REL_ID};
    let kept = bo_opc::rels_part_name(name);
    let mut rels = (media.get(&kept))
        .and_then(|b| bo_opc::parse_relationships(b, &kept).ok())
        .unwrap_or_default();
    let book = workbook_of(name);
    if let Some(data) = (media.get(&book)).filter(|_| depth == 0 && is_chart_name(name)) {
        rels.retain(|r| r.id != WORKBOOK_REL_ID);
        let book = book_part(&book, data);
        let file = book.rsplit('/').next().unwrap_or_default();
        rels.insert(
            0,
            Relationship {
                id: WORKBOOK_REL_ID.into(),
                rel_type: bo_model::ole::REL_PACKAGE.into(),
                target: format!("../embeddings/{file}"),
                mode: TargetMode::Internal,
            },
        );
    }
    if rels.is_empty() {
        return;
    }
    pkg.set_relationships(name, &rels);
    for r in &rels {
        let kind = r.rel_type.rsplit('/').next().unwrap_or_default();
        let content = match kind {
            "chartStyle" => "application/vnd.ms-office.chartstyle+xml",
            "chartColorStyle" => "application/vnd.ms-office.chartcolorstyle+xml",
            "chartUserShapes" => {
                "application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml"
            }
            "themeOverride" => "application/vnd.openxmlformats-officedocument.themeOverride+xml",
            _ => continue,
        };
        let child = bo_opc::resolve_target(name, &r.target);
        let Some(data) = media.get(&child).filter(|_| depth < 4) else {
            continue;
        };
        if pkg.part(&child).is_none() {
            pkg.put_part(&child, data.as_ref().clone());
            ct.set_override(&child, content);
            chart_rels(media, pkg, ct, &child, depth + 1);
        }
    }
}

/// Add `xmlns:{prefix}` to a root start tag that does not declare it.
fn with_namespace(root: &str, prefix: &str, ns: &str) -> String {
    let decl = format!("xmlns:{prefix}=");
    if root.contains(&decl) {
        return root.to_owned();
    }
    match root.rfind('>') {
        Some(i) => format!("{} xmlns:{prefix}=\"{ns}\"{}", &root[..i], &root[i..]),
        None => root.to_owned(),
    }
}

/// Give the paragraph start tag of `xml` a `w14:paraId` when it has none.
fn with_para_id(xml: &str, pid: &str) -> String {
    let Some(end) = xml.find('>') else {
        return xml.to_owned();
    };
    let tag = &xml[..end];
    if tag.contains(":paraId=") {
        return xml.to_owned();
    }
    let at = if tag.ends_with('/') { end - 1 } else { end };
    format!(
        "{} w14:paraId=\"{}\"{}",
        &xml[..at],
        escape(pid),
        &xml[at..]
    )
}

/// CT_PPrBase element order (ECMA-376 Part 1, §17.3.1.26).
const PPR_ORDER: &[&str] = &[
    "pStyle",
    "keepNext",
    "keepLines",
    "pageBreakBefore",
    "framePr",
    "widowControl",
    "numPr",
    "suppressLineNumbers",
    "pBdr",
    "shd",
    "tabs",
    "suppressAutoHyphens",
    "kinsoku",
    "wordWrap",
    "overflowPunct",
    "topLinePunct",
    "autoSpaceDE",
    "autoSpaceDN",
    "bidi",
    "adjustRightInd",
    "snapToGrid",
    "spacing",
    "ind",
    "contextualSpacing",
    "mirrorIndents",
    "suppressOverlap",
    "jc",
    "textDirection",
    "textAlignment",
    "textboxTightWrap",
    "outlineLvl",
    "divId",
    "cnfStyle",
    // [MS-DOCX] 2.6.1.1 w15:collapsed follows CT_PPrBase (as the reference writes it).
    "collapsed",
    "rPr",
    "sectPr",
    "pPrChange",
];

/// CT_RPrBase element order (§17.3.2.28).
const RPR_ORDER: &[&str] = &[
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "caps",
    "smallCaps",
    "strike",
    "dstrike",
    "outline",
    "shadow",
    "emboss",
    "imprint",
    "noProof",
    "snapToGrid",
    "vanish",
    "webHidden",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "highlight",
    "u",
    "effect",
    "bdr",
    "shd",
    "fitText",
    "vertAlign",
    "rtl",
    "cs",
    "em",
    "lang",
    "eastAsianLayout",
    "specVanish",
    "oMath",
    // [MS-DOCX] w14 run extensions (CT_RPr extension sequence).
    "w14:glow",
    "w14:shadow",
    "w14:reflection",
    "w14:textOutline",
    "w14:textFill",
    "w14:scene3d",
    "w14:props3d",
    "w14:ligatures",
    "w14:numForm",
    "w14:numSpacing",
    "w14:stylisticSets",
    "w14:cntxtAlts",
    "rPrChange",
];

/// CT_TblPrBase order (§17.4.60).
const TBLPR_ORDER: &[&str] = &[
    "tblStyle",
    "tblpPr",
    "tblOverlap",
    "bidiVisual",
    "tblStyleRowBandSize",
    "tblStyleColBandSize",
    "tblW",
    "jc",
    "tblCellSpacing",
    "tblInd",
    "tblBorders",
    "shd",
    "tblLayout",
    "tblCellMar",
    "tblLook",
    "tblCaption",
    "tblDescription",
    "tblPrChange",
];

/// CT_TcPr order (§17.4.70).
const TCPR_ORDER: &[&str] = &[
    "cnfStyle",
    "tcW",
    "gridSpan",
    "hMerge",
    "vMerge",
    "tcBorders",
    "shd",
    "noWrap",
    "tcMar",
    "textDirection",
    "tcFitText",
    "vAlign",
    "hideMark",
    "headers",
    "cellIns",
    "cellDel",
    "cellMerge",
    "tcPrChange",
];

/// Local name of the root element of a raw XML fragment (`<w:foo …>` → `foo`).
fn raw_local_name(xml: &str) -> String {
    let t = xml.trim_start();
    let t = t.strip_prefix('<').unwrap_or(t);
    let end = t
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(t.len());
    let q = &t[..end];
    q.rsplit(':').next().unwrap_or(q).to_owned()
}

fn raw_qualified_name(xml: &str) -> String {
    let t = xml.trim_start();
    let t = t.strip_prefix('<').unwrap_or(t);
    let end = t
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(t.len());
    t[..end].to_owned()
}

fn raw_items(raws: &[Raw]) -> Vec<(String, String)> {
    raws.iter()
        .map(|r| (raw_local_name(&r.xml), r.xml.to_string()))
        .collect()
}

/// Join children sorted by their position in `order` (unknown names go last, stable).
fn ordered(order: &[&str], mut items: Vec<(String, String)>) -> String {
    items.sort_by_key(|(n, _)| order.iter().position(|o| o == n).unwrap_or(order.len()));
    items.into_iter().map(|(_, x)| x).collect()
}

/// A footnotePr / endnotePr element (empty string when nothing is set). Section-wide
/// and document-wide (§17.11.11, §17.11.4) share the order of CT_FtnProps /
/// CT_EdnProps: pos, numFmt, numStart, numRestart.
fn note_pr_xml(tag: &str, np: &bo_model::NoteProps) -> String {
    let mut s = String::new();
    if np.is_empty() {
        return s;
    }
    let _ = write!(s, "<w:{tag}>");
    if let Some(p) = np.pos {
        let _ = write!(s, "<w:pos w:val=\"{}\"/>", p.as_str());
    }
    if let Some(f) = &np.fmt {
        let _ = write!(s, "<w:numFmt w:val=\"{}\"/>", escape(f.as_str()));
    }
    if let Some(n) = np.start {
        let _ = write!(s, "<w:numStart w:val=\"{n}\"/>");
    }
    if let Some(r) = np.restart {
        let _ = write!(s, "<w:numRestart w:val=\"{}\"/>", r.as_str());
    }
    let _ = write!(s, "</w:{tag}>");
    s
}

/// §17.6.10 pgBorders: attributes `w:zOrder`, `w:display`, `w:offsetFrom` (written
/// when not the default) and the edges in schema order top, left, bottom, right
/// (§17.6.21, §17.6.7, §17.6.2, §17.6.15), each a `CT_Border` (§17.18.2 `ST_Border`
/// `w:val`, `w:sz`, `w:space`, `w:color`, `w:shadow`, `w:frame`).
fn page_borders_xml(pb: &bo_model::PageBorders) -> String {
    let mut s = String::from("<w:pgBorders");
    if pb.behind {
        s.push_str(" w:zOrder=\"back\"");
    }
    if pb.display != bo_model::PageBorderDisplay::AllPages {
        let _ = write!(s, " w:display=\"{}\"", pb.display.as_str());
    }
    if pb.offset_from_page {
        s.push_str(" w:offsetFrom=\"page\"");
    }
    s.push('>');
    for (tag, e) in ["top", "left", "bottom", "right"].iter().zip(pb.edges()) {
        let Some(e) = e else { continue };
        let b = &e.line;
        let _ = write!(
            s,
            "<w:{tag} w:val=\"{}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"{}\"{}{}{}/>",
            escape(&b.style),
            b.size,
            b.space.min(31),
            b.color
                .map_or_else(|| "auto".to_owned(), bo_model::Color::to_hex),
            theme_attrs(THEME_COLOR, b.theme.as_ref()),
            if e.shadow { " w:shadow=\"1\"" } else { "" },
            if e.frame { " w:frame=\"1\"" } else { "" },
        );
    }
    s.push_str("</w:pgBorders>");
    s
}

/// `CT_SectPrBase` children after the header/footer references (§17.6.17: footnotePr …
/// titlePg), in schema order.
/// CT_Settings children after `w:evenAndOddHeaders` (ECMA-376 Part 1, §17.15.1.78).
const SETTINGS_AFTER_EVEN_ODD: &[&str] = &[
    "bookFoldRevPrinting",
    "bookFoldPrinting",
    "bookFoldPrintingSheets",
    "drawingGridHorizontalSpacing",
    "drawingGridVerticalSpacing",
    "displayHorizontalDrawingGridEvery",
    "displayVerticalDrawingGridEvery",
    "doNotUseMarginsForDrawingGridOrigin",
    "drawingGridHorizontalOrigin",
    "drawingGridVerticalOrigin",
    "doNotShadeFormData",
    "noPunctuationKerning",
    "characterSpacingControl",
    "printTwoOnOne",
    "strictFirstAndLastChars",
    "noLineBreaksAfter",
    "noLineBreaksBefore",
    "savePreviewPicture",
    "doNotValidateAgainstSchema",
    "saveInvalidXml",
    "ignoreMixedContent",
    "alwaysShowPlaceholderText",
    "doNotDemarcateInvalidXml",
    "saveXmlDataOnly",
    "useXSLTWhenSaving",
    "saveThroughXslt",
    "showXMLTags",
    "alwaysMergeEmptyNamespace",
    "updateFields",
    "hdrShapeDefaults",
    "footnotePr",
    "endnotePr",
    "compat",
    "docVars",
    "rsids",
    "mathPr",
    "attachedSchema",
    "themeFontLang",
    "clrSchemeMapping",
    "doNotIncludeSubdocsInStats",
    "doNotAutoCompressPictures",
    "forceUpgrade",
    "captions",
    "readModeInkLockDown",
    "smartTagType",
    "schemaLibrary",
    "shapeDefaults",
    "doNotEmbedSmartTags",
    "decimalSymbol",
    "listSeparator",
];

/// A theme part (DrawingML §20.1.6.9 theme) carrying the document's theme fonts (§20.1.4.1.18
/// fontScheme) and scheme colours (§20.1.4.1.9 clrScheme, srgbClr for every slot; a missing
/// slot black, or white for lt1 / lt2), with the minimal §20.1.4.1.14 fmtScheme (three
/// styles per list).
fn model_theme_xml(f: &bo_model::ThemeFonts, colors: &[(String, bo_model::Color)]) -> String {
    const SLOTS: [&str; 12] = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    let mut clr = String::new();
    for slot in SLOTS {
        let hex = colors.iter().find(|(n, _)| n == slot).map_or_else(
            || {
                if slot.starts_with("lt") {
                    "FFFFFF"
                } else {
                    "000000"
                }
                .to_owned()
            },
            |(_, c)| c.to_hex(),
        );
        let _ = write!(clr, "<a:{slot}><a:srgbClr val=\"{hex}\"/></a:{slot}>");
    }
    let font = |tag: &str, latin: &str, ea: &str, cs: &str| {
        format!(
            "<a:{tag}><a:latin typeface=\"{}\"/><a:ea typeface=\"{}\"/><a:cs typeface=\"{}\"/></a:{tag}>",
            escape(latin),
            escape(ea),
            escape(cs)
        )
    };
    let fills = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let mut lines = String::new();
    for w in [6350, 12700, 19050] {
        let _ = write!(
            lines,
            "<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>"
        );
    }
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"BlueOffice\"><a:themeElements><a:clrScheme name=\"BlueOffice\">{clr}</a:clrScheme><a:fontScheme name=\"BlueOffice\">{}{}</a:fontScheme><a:fmtScheme name=\"BlueOffice\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        font("majorFont", &f.major_latin, &f.major_east_asia, &f.major_cs),
        font("minorFont", &f.minor_latin, &f.minor_east_asia, &f.minor_cs),
    )
}

fn sect_props_xml(sec: &Section) -> String {
    let mut s = String::new();
    s.push_str(&note_pr_xml("footnotePr", &sec.footnote_pr));
    s.push_str(&note_pr_xml("endnotePr", &sec.endnote_pr));
    let bt = match sec.break_type {
        SectionBreak::NextPage => None,
        SectionBreak::Continuous => Some("continuous"),
        SectionBreak::EvenPage => Some("evenPage"),
        SectionBreak::OddPage => Some("oddPage"),
        SectionBreak::NextColumn => Some("nextColumn"),
    };
    if let Some(t) = bt {
        let _ = write!(s, "<w:type w:val=\"{t}\"/>");
    }
    let p = &sec.page;
    let orient = if p.is_landscape() {
        " w:orient=\"landscape\""
    } else {
        ""
    };
    let _ = write!(
            s,
            "<w:pgSz w:w=\"{}\" w:h=\"{}\"{orient}/><w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"{}\"/>",
            p.width.0, p.height.0, p.margin_top.0, p.margin_right.0, p.margin_bottom.0, p.margin_left.0, p.header.0, p.footer.0,
            sec.layout.gutter.0.max(0)
        );
    if let Some(pb) = &sec.page_borders {
        s.push_str(&page_borders_xml(pb));
    }
    // §17.6.8 lnNumType (countBy, start, distance, restart).
    if let Some(ln) = &sec.line_numbers {
        let _ = write!(s, "<w:lnNumType w:countBy=\"{}\"", ln.count_by.max(1));
        if ln.start > 0 {
            let _ = write!(s, " w:start=\"{}\"", ln.start);
        }
        if let Some(d) = ln.distance {
            let _ = write!(s, " w:distance=\"{}\"", d.0.max(0));
        }
        let _ = write!(s, " w:restart=\"{}\"/>", ln.restart.as_str());
    }
    // §17.6.12 pgNumType: @w:fmt (§17.18.59) and @w:start.
    let fmt = sec.layout.page_number_format;
    if sec.page_number_start.is_some() || !fmt.is_decimal() {
        s.push_str("<w:pgNumType");
        if !fmt.is_decimal() {
            let _ = write!(s, " w:fmt=\"{}\"", fmt.as_str());
        }
        if let Some(st) = sec.page_number_start {
            let _ = write!(s, " w:start=\"{st}\"");
        }
        s.push_str("/>");
    }
    s.push_str(&cols_xml(&sec.columns));
    // §17.6.6 formProt (after cols, before titlePg in CT_SectPr).
    if sec.form_unprotected {
        s.push_str("<w:formProt w:val=\"0\"/>");
    }
    // §17.6.23 vAlign (after formProt, before noEndnote / titlePg in CT_SectPrBase).
    if sec.layout.v_align != bo_model::PageVAlign::Top {
        let _ = write!(s, "<w:vAlign w:val=\"{}\"/>", sec.layout.v_align.as_str());
    }
    // §17.11.16 noEndnote.
    if sec.layout.no_endnote {
        s.push_str("<w:noEndnote/>");
    }
    if sec.title_page {
        s.push_str("<w:titlePg/>");
    }
    // §17.6.20 textDirection (after titlePg in CT_SectPrBase).
    if let Some(d) = sec.text_direction.filter(|d| d.rotation() != 0) {
        let _ = write!(s, "<w:textDirection w:val=\"{}\"/>", d.as_str());
    }
    // §17.6.5 docGrid (after textDirection / bidi / rtlGutter in CT_SectPrBase).
    if let Some(g) = sec.layout.doc_grid {
        let _ = write!(
            s,
            "<w:docGrid w:type=\"{}\" w:linePitch=\"{}\"",
            g.kind.as_str(),
            g.line_pitch.0.max(0)
        );
        if g.char_space != 0 {
            let _ = write!(s, " w:charSpace=\"{}\"", g.char_space);
        }
        s.push_str("/>");
    }
    s
}

/// §17.6.4 cols: @num defaults to 1, @space to 720; `w:sep` draws a line between the
/// columns; unequal columns are `w:equalWidth="0"` with one §17.6.3 `w:col` each.
fn cols_xml(c: &bo_model::Columns) -> String {
    let sep = if c.separator { " w:sep=\"1\"" } else { "" };
    if c.unequal() {
        let mut s = format!(
            "<w:cols w:num=\"{}\" w:space=\"{}\"{sep} w:equalWidth=\"0\">",
            c.cols.len(),
            c.space.0.max(0)
        );
        let n = c.cols.len();
        for (i, d) in c.cols.iter().enumerate() {
            let _ = write!(s, "<w:col w:w=\"{}\"", d.width.0.max(0));
            if i + 1 < n {
                let _ = write!(s, " w:space=\"{}\"", d.space.0.max(0));
            }
            s.push_str("/>");
        }
        s.push_str("</w:cols>");
        return s;
    }
    if c.count > 1 {
        format!(
            "<w:cols w:num=\"{}\" w:space=\"{}\"{sep}/>",
            c.count, c.space.0
        )
    } else if c.space.0 != 720 || c.separator {
        format!("<w:cols w:space=\"{}\"{sep}/>", c.space.0)
    } else {
        String::new()
    }
}

/// Children of a §17.4.70 tcPr (with §17.13.5.36 tcPrChange), unordered.
fn tcpr_items(p: &bo_model::CellProps) -> Vec<(String, String)> {
    let mut items: Vec<(String, String)> = Vec::new();
    if let Some(w) = p.width {
        items.push(("tcW".into(), width_xml("tcW", w)));
    }
    if p.grid_span > 1 {
        items.push((
            "gridSpan".into(),
            format!("<w:gridSpan w:val=\"{}\"/>", p.grid_span),
        ));
    }
    if let Some(v) = p.v_merge {
        items.push((
            "vMerge".into(),
            match v {
                VMerge::Restart => "<w:vMerge w:val=\"restart\"/>".into(),
                VMerge::Continue => "<w:vMerge/>".into(),
            },
        ));
    }
    if p.borders.is_some() || p.diagonals.iter().any(Option::is_some) {
        let mut x = borders_xml("tcBorders", &p.borders.clone().unwrap_or_default(), false);
        // ECMA-376 Part 1, §17.4.80 tl2br and §17.4.79 tr2bl close the sequence.
        x.truncate(x.len() - "</w:tcBorders>".len());
        for (tag, d) in [("tl2br", &p.diagonals[0]), ("tr2bl", &p.diagonals[1])] {
            if let Some(d) = d {
                x.push_str(&border_xml(tag, d));
            }
        }
        x.push_str("</w:tcBorders>");
        items.push(("tcBorders".into(), x));
    }
    if p.shading.is_some() || p.shading_pattern.is_some() {
        // §17.4.32 shd: pattern (§17.18.78), pattern colour and fill.
        items.push((
            "shd".into(),
            shd_xml(
                p.shading,
                p.shading_theme.as_ref(),
                p.shading_pattern.as_ref(),
            ),
        ));
    }
    // ECMA-376 Part 1, §17.4.72 textDirection.
    if let Some(d) = p.text_direction {
        items.push((
            "textDirection".into(),
            format!("<w:textDirection w:val=\"{}\"/>", d.as_str()),
        ));
    }
    if let Some(v) = p.v_align {
        let v = match v {
            CellVAlign::Top => "top",
            CellVAlign::Center => "center",
            CellVAlign::Bottom => "bottom",
        };
        items.push(("vAlign".into(), format!("<w:vAlign w:val=\"{v}\"/>")));
    }
    items.extend(raw_items(&p.unknown));
    // §17.13.5.4 cellIns / §17.13.5.3 cellDel / §17.13.5.6 cellMerge (one of them).
    if let Some(m) = &p.ins {
        items.push((
            "cellIns".into(),
            format!("<w:cellIns{}/>", rev_attrs(&m.info)),
        ));
    } else if let Some(m) = &p.del {
        items.push((
            "cellDel".into(),
            format!("<w:cellDel{}/>", rev_attrs(&m.info)),
        ));
    } else if let Some(m) = &p.merge {
        // §17.18.1 ST_AnnotationVMerge
        let vm = |v: Option<VMerge>| match v {
            Some(VMerge::Restart) => "rest",
            Some(VMerge::Continue) => "cont",
            None => "",
        };
        let mut a = rev_attrs(&m.info);
        if m.v_merge.is_some() {
            let _ = write!(a, " w:vMerge=\"{}\"", vm(m.v_merge));
        }
        if m.v_merge_orig.is_some() {
            let _ = write!(a, " w:vMergeOrig=\"{}\"", vm(m.v_merge_orig));
        }
        items.push(("cellMerge".into(), format!("<w:cellMerge{a}/>")));
    }
    if let Some(ch) = &p.change {
        let old = ordered(TCPR_ORDER, tcpr_items(&ch.old.bare()));
        items.push((
            "tcPrChange".into(),
            format!(
                "<w:tcPrChange{}><w:tcPr>{old}</w:tcPr></w:tcPrChange>",
                rev_attrs(&ch.info)
            ),
        ));
    }
    items
}

thread_local! {
    /// Revision ids written so far and the counter for fresh ones (see [`unique_id`]).
    static WRITTEN_IDS: std::cell::RefCell<(std::collections::HashSet<i32>, i32)> =
        std::cell::RefCell::new((std::collections::HashSet::new(), 0));
}

/// Forget the revision ids of the previous [`write_docx`].
fn reset_ids() {
    WRITTEN_IDS.with(|c| *c.borrow_mut() = (std::collections::HashSet::new(), 900_000_000));
}

/// A revision id unique in the part set being written: annotation ids must be
/// unique (ECMA-376 Part 1, §17.13.1 `w:id`), but one edit marks several elements
/// (cells of a column, paragraphs of a deletion) with one revision. The first element
/// keeps the id, later ones get fresh ids.
fn unique_id(id: i32) -> i32 {
    WRITTEN_IDS.with(|c| {
        let mut c = c.borrow_mut();
        if c.0.insert(id) {
            return id;
        }
        loop {
            c.1 += 1;
            let n = c.1;
            if c.0.insert(n) {
                return n;
            }
        }
    })
}

/// `w:id`, `w:author`, `w:date` of a tracked change (§17.13.5 `CT_TrackChange`).
fn rev_attrs(info: &RevisionInfo) -> String {
    let mut s = format!(
        " w:id=\"{}\" w:author=\"{}\"",
        unique_id(info.id),
        escape(&info.author)
    );
    if let Some(d) = &info.date {
        let _ = write!(s, " w:date=\"{}\"", escape(d));
    }
    s
}

/// Where a verbatim child of a table row belongs (§17.4.79 `CT_Row`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowPart {
    /// `w:tblPrEx`, before the row properties.
    Exceptions,
    /// Inside `w:trPr` (`CT_TrPrBase`, §17.4.82).
    Properties,
    /// Beside the cells (range markup).
    Content,
}

/// The place of the row child `name`; `None` for one written from the model.
fn row_part(name: &str) -> Option<RowPart> {
    match name {
        "trPrChange" => None,
        "tblPrEx" => Some(RowPart::Exceptions),
        "bookmarkStart"
        | "bookmarkEnd"
        | "commentRangeStart"
        | "commentRangeEnd"
        | "permStart"
        | "permEnd"
        | "proofErr"
        | "moveFromRangeStart"
        | "moveFromRangeEnd"
        | "moveToRangeStart"
        | "moveToRangeEnd"
        | "customXml"
        | "customXmlInsRangeStart"
        | "customXmlInsRangeEnd"
        | "customXmlDelRangeStart"
        | "customXmlDelRangeEnd"
        | "customXmlMoveFromRangeStart"
        | "customXmlMoveFromRangeEnd"
        | "customXmlMoveToRangeStart"
        | "customXmlMoveToRangeEnd" => Some(RowPart::Content),
        _ => Some(RowPart::Properties),
    }
}

/// Elements whose id must be the only one of its kind in the part: tracked changes
/// (§17.13.5 `CT_TrackChange`; the ranges of a move share theirs) and §20.4.2.5 `wp:docPr`.
const UNIQUE_ID_TAGS: &[&str] = &[
    "w:ins",
    "w:del",
    "w:moveFrom",
    "w:moveTo",
    "w:rPrChange",
    "w:pPrChange",
    "w:sectPrChange",
    "w:tblPrChange",
    "w:tblPrExChange",
    "w:trPrChange",
    "w:tcPrChange",
    "w:cellIns",
    "w:cellDel",
    "w:cellMerge",
    "w:numberingChange",
    "wp:docPr",
];

/// `xml` with a new id for every later element of [`UNIQUE_ID_TAGS`] that repeats one:
/// a copied paragraph keeps its text verbatim, a new picture is numbered without knowing
/// the ones kept verbatim. `None` when nothing repeats. The two forms of one text box
/// (`mc:Choice`, `mc:Fallback`) hold the same ids on purpose.
fn unique_part_ids(xml: &str) -> Option<String> {
    let mut found: Vec<(bool, std::ops::Range<usize>, u32)> = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find('<') {
        let start = at + i;
        if xml[start..].starts_with("<mc:Fallback") {
            let Some(end) = xml[start..].find("</mc:Fallback>") else {
                break;
            };
            at = start + end + 1;
            continue;
        }
        let Some(len) = xml[start..].find('>') else {
            break;
        };
        let tag = &xml[start + 1..start + len];
        at = start + len;
        let name = tag.split([' ', '/', '\n']).next().unwrap_or_default();
        if !name.starts_with('w') || !UNIQUE_ID_TAGS.contains(&name) {
            continue;
        }
        let drawing = name == "wp:docPr";
        let attr = if drawing { " id=\"" } else { " w:id=\"" };
        let Some(v) = tag.find(attr).map(|p| p + attr.len()) else {
            continue;
        };
        let Some(n) = tag[v..].find('"') else {
            continue;
        };
        if let Ok(id) = tag[v..v + n].parse() {
            found.push((drawing, start + 1 + v..start + 1 + v + n, id));
        }
    }
    let mut used: std::collections::HashSet<(bool, u32)> =
        found.iter().map(|(d, _, id)| (*d, *id)).collect();
    if used.len() == found.len() {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    let mut next = [900_000_000u32, 1000];
    let mut out = String::with_capacity(xml.len() + 64);
    let mut from = 0;
    for (drawing, range, id) in found {
        if seen.insert((drawing, id)) {
            continue;
        }
        let n = &mut next[usize::from(drawing)];
        while !used.insert((drawing, *n)) {
            *n += 1;
        }
        out.push_str(&xml[from..range.start]);
        let _ = write!(out, "{n}");
        from = range.end;
    }
    out.push_str(&xml[from..]);
    Some(out)
}

/// A run-level track-change container around `inner`.
fn rev_wrap(tag: &str, info: &RevisionInfo, inner: &str) -> String {
    format!("<w:{tag}{}>{inner}</w:{tag}>", rev_attrs(info))
}

/// Paragraph-mark revisions (§17.13.5.16 ins / §17.13.5.15 del in `w:pPr/w:rPr`).
fn mark_revisions(p: &ParaProps) -> String {
    let mut s = String::new();
    // EG_ParaRPrTrackChanges is a sequence: ins, del, moveFrom, moveTo.
    for (tag, m, moved) in [
        ("ins", &p.mark_ins, false),
        ("del", &p.mark_del, false),
        ("moveFrom", &p.mark_del, true),
        ("moveTo", &p.mark_ins, true),
    ] {
        if let Some(m) = m.as_ref().filter(|m| m.moved == moved) {
            let _ = write!(s, "<w:{tag}{}/>", rev_attrs(&m.info));
        }
    }
    s
}

/// ECMA-376 Part 1, §17.3.2.20 lang (`None` when no attribute is set).
fn lang_item(l: &Lang) -> Option<(String, String)> {
    if l.is_empty() {
        return None;
    }
    let mut s = String::from("<w:lang");
    for (k, v) in [
        ("val", &l.val),
        ("eastAsia", &l.east_asia),
        ("bidi", &l.bidi),
    ] {
        if let Some(v) = v {
            let _ = write!(s, " w:{k}=\"{}\"", escape(v));
        }
    }
    s.push_str("/>");
    Some(("lang".into(), s))
}

/// CT_ParaRPr order (§17.3.1.29): the revision marks, then the CT_RPrBase children.
const PARA_RPR_ORDER: &[&str] = &[
    "ins",
    "del",
    "moveFrom",
    "moveTo",
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "caps",
    "smallCaps",
    "strike",
    "dstrike",
    "outline",
    "shadow",
    "emboss",
    "imprint",
    "noProof",
    "snapToGrid",
    "vanish",
    "webHidden",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "highlight",
    "u",
    "effect",
    "bdr",
    "shd",
    "fitText",
    "vertAlign",
    "rtl",
    "cs",
    "em",
    "lang",
    "eastAsianLayout",
    "specVanish",
    "oMath",
    // [MS-DOCX] w14 run extensions (CT_RPr extension sequence).
    "w14:glow",
    "w14:shadow",
    "w14:reflection",
    "w14:textOutline",
    "w14:textFill",
    "w14:scene3d",
    "w14:props3d",
    "w14:ligatures",
    "w14:numForm",
    "w14:numSpacing",
    "w14:stylisticSets",
    "w14:cntxtAlts",
    "rPrChange",
];

/// End (exclusive) of the tag starting at `at` (`<`), skipping quoted attribute values.
fn tag_end(xml: &str, at: usize) -> Option<usize> {
    let mut quote = None;
    for (i, c) in xml[at..].char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at + i + 1),
            _ => {}
        }
    }
    None
}

/// `element` (verbatim XML) with `extra` children added, all children sorted by `order`. The
/// element is returned unchanged when it cannot be split into its children.
fn with_children(element: &str, order: &[&str], extra: Vec<(String, String)>) -> String {
    let Some(open_end) = tag_end(element, 0) else {
        return element.to_owned();
    };
    let open = &element[..open_end];
    if let Some(open) = open.strip_suffix("/>") {
        let name = open
            .trim_start_matches('<')
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or_default();
        return format!("{}>{}</{name}>", open.trim_end(), ordered(order, extra));
    }
    let mut items = extra;
    let mut pos = open_end;
    let mut close = None;
    while pos < element.len() {
        let Some(lt) = element[pos..].find('<').map(|i| pos + i) else {
            break;
        };
        if element[lt..].starts_with("</") {
            close = Some(lt);
            break;
        }
        // One child element (with its descendants).
        let mut depth = 0i32;
        let mut at = lt;
        let mut end = None;
        while let Some(te) = tag_end(element, at) {
            let tag = &element[at..te];
            if tag.starts_with("</") {
                depth -= 1;
            } else if !(tag.ends_with("/>") || tag.starts_with("<?") || tag.starts_with("<!")) {
                depth += 1;
            }
            if depth <= 0 {
                end = Some(te);
                break;
            }
            match element[te..].find('<') {
                Some(i) => at = te + i,
                None => break,
            }
        }
        let Some(end) = end else {
            return element.to_owned();
        };
        let child = &element[lt..end];
        items.push((raw_local_name(child), child.to_owned()));
        pos = end;
    }
    let Some(close) = close else {
        return element.to_owned();
    };
    format!("{open}{}{}", ordered(order, items), &element[close..])
}

fn flag(name: &str, v: Option<bool>) -> Option<(String, String)> {
    v.map(|b| {
        (
            name.to_owned(),
            if b {
                format!("<w:{name}/>")
            } else {
                format!("<w:{name} w:val=\"0\"/>")
            },
        )
    })
}

fn jc(a: Alignment) -> &'static str {
    match a {
        Alignment::Left => "left",
        Alignment::Center => "center",
        Alignment::Right => "right",
        Alignment::Justify => "both",
        Alignment::Distribute => "distribute",
    }
}

fn border_xml(tag: &str, b: &Border) -> String {
    // §17.18.2 CT_Border: w:val, w:sz, w:space, w:color, w:shadow, w:frame.
    format!(
        "<w:{tag} w:val=\"{}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"{}\"{}{}{}/>",
        escape(&b.style),
        b.size,
        b.space,
        b.color.map_or("auto".to_owned(), bo_model::Color::to_hex),
        theme_attrs(THEME_COLOR, b.theme.as_ref()),
        if b.shadow { " w:shadow=\"1\"" } else { "" },
        if b.frame { " w:frame=\"1\"" } else { "" },
    )
}

/// Attribute names of a theme colour: the colour, its tint and its shade.
const THEME_COLOR: [&str; 3] = ["themeColor", "themeTint", "themeShade"];
const THEME_FILL: [&str; 3] = ["themeFill", "themeFillTint", "themeFillShade"];

/// Theme colour attributes (§17.18.97 ST_ThemeColor, §17.18.38 ST_UcharHexNumber), each after
/// a space; empty without a theme colour.
fn theme_attrs(names: [&str; 3], theme: Option<&bo_model::ThemeColorRef>) -> String {
    let Some(t) = theme else {
        return String::new();
    };
    let mut x = format!(" w:{}=\"{}\"", names[0], escape(&t.name));
    for (name, v) in [(names[1], t.tint), (names[2], t.shade)] {
        if let Some(v) = v {
            let _ = write!(x, " w:{name}=\"{v:02X}\"");
        }
    }
    x
}

/// §17.3.5 CT_Shd (`w:val` §17.18.78 pattern, `w:color` pattern colour, `w:fill`, each with
/// its theme colour) of a run, paragraph or cell; no pattern = `clear`.
fn shd_xml(
    fill: Option<bo_model::Color>,
    fill_theme: Option<&bo_model::ThemeColorRef>,
    pat: Option<&bo_model::run_fx::ShadingPattern>,
) -> String {
    let (val, color) = pat.map_or(("clear", None), |s| (s.val.as_str(), s.color));
    format!(
        "<w:shd w:val=\"{}\" w:color=\"{}\"{} w:fill=\"{}\"{}/>",
        escape(val),
        color.map_or_else(|| "auto".to_owned(), bo_model::Color::to_hex),
        theme_attrs(THEME_COLOR, pat.and_then(|p| p.theme.as_ref())),
        fill.map_or_else(|| "auto".to_owned(), bo_model::Color::to_hex),
        theme_attrs(THEME_FILL, fill_theme),
    )
}

fn borders_xml(container: &str, b: &Borders, paragraph: bool) -> String {
    let mut s = format!("<w:{container}>");
    let edges: [(&str, &Option<Border>); 6] = [
        ("top", &b.top),
        ("left", &b.left),
        ("bottom", &b.bottom),
        ("right", &b.right),
        (if paragraph { "between" } else { "insideH" }, &b.inside_h),
        ("insideV", &b.inside_v),
    ];
    for (tag, e) in edges {
        if paragraph && tag == "insideV" {
            continue;
        }
        if let Some(e) = e {
            s.push_str(&border_xml(tag, e));
        }
    }
    let _ = write!(s, "</w:{container}>");
    s
}

fn width_xml(tag: &str, w: TableWidth) -> String {
    match w {
        TableWidth::Auto => format!("<w:{tag} w:w=\"0\" w:type=\"auto\"/>"),
        TableWidth::Dxa(t) => format!("<w:{tag} w:w=\"{}\" w:type=\"dxa\"/>", t.0),
        TableWidth::Pct(p) => format!("<w:{tag} w:w=\"{p}\" w:type=\"pct\"/>"),
    }
}

/// Attributes of `framePr` the model holds (ECMA-376 Part 1, §17.3.1.11).
const FRAME_ATTRS: &[&str] = &[
    "w", "h", "hRule", "x", "y", "xAlign", "yAlign", "hAnchor", "vAnchor", "hSpace", "vSpace",
    "wrap",
];

/// The attributes of an element start tag as (qualified name, raw value) pairs, the
/// values as written (still escaped).
fn raw_attributes(xml: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let t = xml.trim_start().strip_prefix('<').unwrap_or(xml);
    let Some(name_end) = t.find(|c: char| c.is_whitespace() || c == '>' || c == '/') else {
        return out;
    };
    let mut rest = &t[name_end..];
    loop {
        rest = rest.trim_start();
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim();
        if key.is_empty() || key.contains(['>', '/', '<']) {
            break;
        }
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(close) = after[1..].find(quote) else {
            break;
        };
        out.push((key, &after[1..=close]));
        rest = &after[close + 2..];
    }
    out
}

/// The model's view of a source `framePr` element (as the reader builds it).
fn frame_from_raw(xml: &str) -> bo_model::FloatingFrame {
    let attrs = raw_attributes(xml);
    let get = |n: &str| {
        attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(n))
            .map(|(_, v)| (*v).to_owned())
    };
    let tw = |n: &str| {
        get(n)
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| bo_model::Twips(v as i32))
    };
    bo_model::FloatingFrame {
        width: tw("w"),
        height: tw("h"),
        height_rule: get("hRule"),
        x: tw("x"),
        y: tw("y"),
        x_align: get("xAlign"),
        y_align: get("yAlign"),
        h_anchor: get("hAnchor"),
        v_anchor: get("vAnchor"),
        h_space: tw("hSpace"),
        v_space: tw("vSpace"),
        wrap: get("wrap"),
    }
}

/// §17.3.1.11 framePr of a floating frame: the source element verbatim while the
/// modelled attributes still match it, otherwise the modelled attributes (size
/// `w:w` / `w:h` / `w:hRule` §17.18.37, offsets `w:x` / `w:y`, alignments `w:xAlign` /
/// `w:yAlign` §17.18.106 / §17.18.109, anchors `w:hAnchor` / `w:vAnchor` §17.18.35,
/// distances `w:hSpace` / `w:vSpace`, `w:wrap` §17.18.104) followed by the source's
/// other attributes (`w:anchorLock`, `w:dropCap="none"`, `w:lines`, …).
fn floating_frame_xml(f: &bo_model::FloatingFrame, raw: Option<&str>) -> String {
    if let Some(raw) = raw.filter(|r| frame_from_raw(r) == *f) {
        return raw.to_owned();
    }
    let mut s = String::from("<w:framePr");
    let twips = [
        ("w", f.width),
        ("h", f.height),
        ("x", f.x),
        ("y", f.y),
        ("hSpace", f.h_space),
        ("vSpace", f.v_space),
    ];
    let strings = [
        ("hRule", &f.height_rule),
        ("xAlign", &f.x_align),
        ("yAlign", &f.y_align),
        ("hAnchor", &f.h_anchor),
        ("vAnchor", &f.v_anchor),
        ("wrap", &f.wrap),
    ];
    for name in FRAME_ATTRS {
        if let Some((_, Some(v))) = twips.iter().find(|(n, _)| n == name) {
            let _ = write!(s, " w:{name}=\"{}\"", v.0);
        } else if let Some((_, Some(v))) = strings.iter().find(|(n, _)| n == name) {
            let _ = write!(s, " w:{name}=\"{}\"", escape(v));
        }
    }
    if let Some(raw) = raw {
        for (key, value) in raw_attributes(raw) {
            let local = key.rsplit(':').next().unwrap_or(key);
            if key.starts_with("xmlns") || FRAME_ATTRS.contains(&local) {
                continue;
            }
            let _ = write!(s, " w:{local}=\"{value}\"");
        }
    }
    s.push_str("/>");
    s
}

fn ppr_children(p: &ParaProps) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    if let Some(s) = &p.style {
        v.push((
            "pStyle".into(),
            format!("<w:pStyle w:val=\"{}\"/>", escape(s)),
        ));
    }
    v.extend(flag("keepNext", p.keep_next));
    v.extend(flag("keepLines", p.keep_lines));
    v.extend(flag("pageBreakBefore", p.page_break_before));
    // §17.3.1.11 framePr of a drop cap (§17.18.20 ST_DropCap): the frame wraps the
    // following text and is anchored to it (§17.3.1.11 wrap, vAnchor, hAnchor).
    if let Some(f) = &p.frame {
        let hs = if f.h_space.0 > 0 {
            format!(" w:hSpace=\"{}\"", f.h_space.0)
        } else {
            String::new()
        };
        v.push((
            "framePr".into(),
            format!(
                "<w:framePr w:dropCap=\"{}\" w:lines=\"{}\"{hs} w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"{}\"/>",
                f.drop_cap.as_str(),
                f.lines.clamp(1, 10),
                if f.drop_cap == bo_model::DropCap::Margin && !f.text_anchor {
                    "page"
                } else {
                    "text"
                }
            ),
        ));
    }
    // §17.3.1.11 framePr of a floating text frame, from the model; the source element
    // (kept in `unknown`) supplies the attributes the model does not hold.
    if let (None, Some(f)) = (&p.frame, &p.floating_frame) {
        let raw = p
            .unknown
            .iter()
            .find(|r| raw_local_name(&r.xml) == "framePr")
            .map(|r| r.xml.as_ref());
        v.push(("framePr".into(), floating_frame_xml(f, raw)));
    }
    v.extend(flag("widowControl", p.widow_control));
    // §17.3.1.35 suppressLineNumbers / §17.3.1.34 suppressAutoHyphens
    v.extend(flag("suppressLineNumbers", p.suppress_line_numbers));
    v.extend(flag("suppressAutoHyphens", p.suppress_auto_hyphens));
    // §17.3.1.32 snapToGrid
    v.extend(flag("snapToGrid", p.snap_to_grid));
    if let Some(n) = p.num {
        v.push((
            "numPr".into(),
            format!(
                "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                n.ilvl, n.num_id
            ),
        ));
    }
    if let Some(b) = &p.borders {
        v.push(("pBdr".into(), borders_xml("pBdr", b, true)));
    }
    if p.shading.is_some() || p.shading_pattern.is_some() {
        // §17.3.1.31 shd: pattern (§17.18.78), pattern colour and fill.
        v.push((
            "shd".into(),
            shd_xml(
                p.shading,
                p.shading_theme.as_ref(),
                p.shading_pattern.as_ref(),
            ),
        ));
    }
    if let Some(tabs) = &p.tabs {
        let mut s = String::from("<w:tabs>");
        for t in tabs {
            let a = match t.align {
                TabAlign::Left => "left",
                TabAlign::Center => "center",
                TabAlign::Right => "right",
                TabAlign::Decimal => "decimal",
                TabAlign::Bar => "bar",
                TabAlign::Clear => "clear",
            };
            let l = match t.leader {
                TabLeader::None => "",
                TabLeader::Dot => " w:leader=\"dot\"",
                TabLeader::Hyphen => " w:leader=\"hyphen\"",
                TabLeader::Underscore => " w:leader=\"underscore\"",
            };
            let _ = write!(s, "<w:tab w:val=\"{a}\"{l} w:pos=\"{}\"/>", t.pos.0);
        }
        s.push_str("</w:tabs>");
        if !tabs.is_empty() {
            v.push(("tabs".into(), s));
        }
    }
    if p.space_before.is_some() || p.space_after.is_some() || p.line_spacing.is_some() {
        let mut s = String::from("<w:spacing");
        if let Some(x) = p.space_before {
            let _ = write!(s, " w:before=\"{}\"", x.0);
        }
        if let Some(x) = p.space_after {
            let _ = write!(s, " w:after=\"{}\"", x.0);
        }
        match p.line_spacing {
            Some(LineSpacing::Auto(x)) => {
                let _ = write!(s, " w:line=\"{x}\" w:lineRule=\"auto\"");
            }
            Some(LineSpacing::Exact(x)) => {
                let _ = write!(s, " w:line=\"{}\" w:lineRule=\"exact\"", x.0);
            }
            Some(LineSpacing::AtLeast(x)) => {
                let _ = write!(s, " w:line=\"{}\" w:lineRule=\"atLeast\"", x.0);
            }
            None => {}
        }
        s.push_str("/>");
        v.push(("spacing".into(), s));
    }
    if p.indent_left.is_some() || p.indent_right.is_some() || p.indent_first_line.is_some() {
        let mut s = String::from("<w:ind");
        if let Some(x) = p.indent_left {
            let _ = write!(s, " w:left=\"{}\"", x.0);
        }
        if let Some(x) = p.indent_right {
            let _ = write!(s, " w:right=\"{}\"", x.0);
        }
        match p.indent_first_line {
            Some(x) if x.0 < 0 => {
                let _ = write!(s, " w:hanging=\"{}\"", -x.0);
            }
            Some(x) => {
                let _ = write!(s, " w:firstLine=\"{}\"", x.0);
            }
            None => {}
        }
        s.push_str("/>");
        v.push(("ind".into(), s));
    }
    v.extend(flag("autoSpaceDE", p.auto_space_de)); // §17.3.1.2
    v.extend(flag("autoSpaceDN", p.auto_space_dn)); // §17.3.1.3
    v.extend(flag("contextualSpacing", p.contextual_spacing));
    // §17.3.1.18 mirrorIndents (after contextualSpacing in CT_PPrBase).
    v.extend(flag("mirrorIndents", p.mirror_indents));
    v.extend(flag("bidi", p.bidi)); // §17.3.1.6
    if let Some(a) = p.align {
        v.push(("jc".into(), format!("<w:jc w:val=\"{}\"/>", jc(a))));
    }
    if let Some(l) = p.outline_level {
        v.push((
            "outlineLvl".into(),
            format!("<w:outlineLvl w:val=\"{l}\"/>"),
        ));
    }
    // [MS-DOCX] 2.6.1.1 collapsed, its namespace declared on the element.
    if let Some(c) = p.collapsed {
        let val = if c { "" } else { " w:val=\"0\"" };
        v.push((
            "collapsed".into(),
            format!("<w15:collapsed xmlns:w15=\"{W15_NS}\"{val}/>"),
        ));
    }
    let marks = mark_revisions(p);
    // Modelled children of the paragraph mark rPr besides its revisions (§17.3.1.29).
    let mut extra: Vec<(String, String)> = Vec::new();
    extra.extend(flag("noProof", p.mark_no_proof)); // §17.3.2.21
    if let Some(l) = &p.mark_lang {
        extra.extend(lang_item(l)); // §17.3.2.20
    }
    let mut has_rpr = false;
    for (name, xml) in raw_items(&p.unknown) {
        if name == "framePr" && p.frame.is_none() && p.floating_frame.is_some() {
            // Written from the model above (§17.3.1.11).
            continue;
        }
        if name == "rPr" && (!marks.is_empty() || !extra.is_empty()) {
            // CT_ParaRPr: ins/del/moveFrom/moveTo come first (§17.3.1.29).
            has_rpr = true;
            let xml = match xml.find('>') {
                Some(i) if xml[..i].ends_with('/') => {
                    format!("{}>{marks}</w:rPr>", &xml[..i - 1])
                }
                Some(i) => format!("{}{marks}{}", &xml[..=i], &xml[i + 1..]),
                None => xml,
            };
            let xml = if extra.is_empty() {
                xml
            } else {
                with_children(&xml, PARA_RPR_ORDER, extra.clone())
            };
            v.push((name, xml));
        } else {
            v.push((name, xml));
        }
    }
    // The look of the mark, where no source element holds it.
    if !has_rpr && !v.iter().any(|(name, _)| name == "rPr") {
        if let Some(m) = &p.mark_run {
            let own = rpr_children(m).into_iter();
            extra.extend(own.filter(|(name, _)| !matches!(name.as_str(), "noProof" | "lang")));
        }
    }
    if !has_rpr && (!marks.is_empty() || !extra.is_empty()) {
        v.push((
            "rPr".into(),
            format!("<w:rPr>{marks}{}</w:rPr>", ordered(PARA_RPR_ORDER, extra)),
        ));
    }
    if let Some(c) = &p.change {
        // §17.13.5.29 pPrChange holds a CT_PPrBase (no rPr / sectPr / pPrChange).
        let mut old = c.old.clone();
        old.change = None;
        old.mark_ins = None;
        old.mark_del = None;
        let inner: Vec<(String, String)> = ppr_children(&old)
            .into_iter()
            .filter(|(n, _)| !matches!(n.as_str(), "rPr" | "sectPr" | "pPrChange"))
            .collect();
        v.push((
            "pPrChange".into(),
            format!(
                "<w:pPrChange{}><w:pPr>{}</w:pPr></w:pPrChange>",
                rev_attrs(&c.info),
                ordered(PPR_ORDER, inner)
            ),
        ));
    }
    v
}

fn rpr_children(p: &RunProps) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    if let Some(s) = &p.style {
        v.push((
            "rStyle".into(),
            format!("<w:rStyle w:val=\"{}\"/>", escape(s)),
        ));
    }
    // §17.3.2.26 rFonts: an ascii font without an hAnsi font is written for both.
    let (h_ansi, h_theme) = if p.font_h_ansi.is_none() && p.theme_h_ansi.is_none() {
        (p.font.as_ref(), p.theme_ascii.as_ref())
    } else {
        (p.font_h_ansi.as_ref(), p.theme_h_ansi.as_ref())
    };
    let attrs = [
        ("ascii", p.font.as_ref()),
        ("hAnsi", h_ansi),
        ("eastAsia", p.font_east_asia.as_ref()),
        ("cs", p.font_cs.as_ref()),
        ("asciiTheme", p.theme_ascii.as_ref()),
        ("hAnsiTheme", h_theme),
        ("eastAsiaTheme", p.theme_east_asia.as_ref()),
        ("cstheme", p.theme_cs.as_ref()),
        ("hint", p.font_hint.as_ref()),
    ];
    if attrs.iter().any(|(_, v)| v.is_some()) {
        let mut s = String::from("<w:rFonts");
        for (k, val) in attrs {
            if let Some(f) = val {
                let _ = write!(s, " w:{k}=\"{}\"", escape(f));
            }
        }
        s.push_str("/>");
        v.push(("rFonts".into(), s));
    }
    v.extend(flag("b", p.bold));
    v.extend(flag("i", p.italic));
    v.extend(flag("caps", p.caps));
    v.extend(flag("smallCaps", p.small_caps));
    v.extend(flag("strike", p.strike));
    v.extend(flag("dstrike", p.double_strike));
    v.extend(flag("outline", p.outline)); // §17.3.2.23
    v.extend(flag("shadow", p.shadow)); // §17.3.2.31
    v.extend(flag("emboss", p.emboss)); // §17.3.2.13
    v.extend(flag("imprint", p.imprint)); // §17.3.2.18
    v.extend(flag("vanish", p.hidden));
    if let Some(w) = p.scale {
        // §17.3.2.43 w (ST_TextScale)
        v.push(("w".into(), format!("<w:w w:val=\"{}\"/>", w.clamp(1, 600))));
    }
    if let Some(pos) = p.position {
        // §17.3.2.24 position
        v.push(("position".into(), format!("<w:position w:val=\"{pos}\"/>")));
    }
    if let Some(b) = &p.border {
        v.push(("bdr".into(), border_xml("bdr", b))); // §17.3.2.4
    }
    if let Some(ea) = &p.east_asian {
        // §17.3.2.10 eastAsianLayout
        let mut s = String::from("<w:eastAsianLayout");
        if let Some(id) = ea.id {
            let _ = write!(s, " w:id=\"{id}\"");
        }
        let on = |b: bool| if b { "1" } else { "0" };
        if let Some(c) = ea.combine {
            let _ = write!(s, " w:combine=\"{}\"", on(c));
        }
        if let Some(b) = &ea.combine_brackets {
            let _ = write!(s, " w:combineBrackets=\"{}\"", escape(b));
        }
        if let Some(c) = ea.vert {
            let _ = write!(s, " w:vert=\"{}\"", on(c));
        }
        if let Some(c) = ea.vert_compress {
            let _ = write!(s, " w:vertCompress=\"{}\"", on(c));
        }
        s.push_str("/>");
        v.push(("eastAsianLayout".into(), s));
    }
    if let Some(fx) = &p.effects {
        v.extend(crate::textfx::w14_items(fx));
    }
    // §17.3.2.6 color: `w:val` plus the theme colour it came from (themeColor,
    // themeTint, themeShade); `auto` when only the theme colour is known.
    if p.color.is_some() || p.theme_color.is_some() {
        let x = format!(
            "<w:color w:val=\"{}\"{}/>",
            p.color
                .map_or_else(|| "auto".to_owned(), bo_model::Color::to_hex),
            theme_attrs(THEME_COLOR, p.theme_color.as_ref()),
        );
        v.push(("color".into(), x));
    }
    if let Some(s) = p.spacing {
        v.push(("spacing".into(), format!("<w:spacing w:val=\"{}\"/>", s.0)));
    }
    if let Some(k) = p.kern {
        v.push(("kern".into(), format!("<w:kern w:val=\"{}\"/>", k.0)));
    }
    if let Some(sz) = p.size {
        v.push(("sz".into(), format!("<w:sz w:val=\"{}\"/>", sz.0)));
    }
    if let Some(h) = p.highlight {
        v.push((
            "highlight".into(),
            format!("<w:highlight w:val=\"{}\"/>", h.highlight_name()),
        ));
    }
    if let Some(u) = p.underline {
        // §17.3.2.40 u, §17.18.99 ST_Underline
        // §17.3.2.40 @w:color: the underline colour (absent = automatic).
        let color = p.underline_color.map_or_else(String::new, |c| {
            let theme = theme_attrs(THEME_COLOR, p.underline_theme.as_ref());
            format!(" w:color=\"{}\"{theme}", c.to_hex())
        });
        v.push((
            "u".into(),
            format!("<w:u w:val=\"{}\"{color}/>", u.as_str()),
        ));
    }
    if p.shading.is_some() || p.shading_pattern.is_some() {
        // §17.3.2.32 shd: pattern (§17.18.78), pattern colour and fill.
        v.push((
            "shd".into(),
            shd_xml(
                p.shading,
                p.shading_theme.as_ref(),
                p.shading_pattern.as_ref(),
            ),
        ));
    }
    if let Some(va) = p.vert_align {
        let val = match va {
            VertAlign::Baseline => "baseline",
            VertAlign::Superscript => "superscript",
            VertAlign::Subscript => "subscript",
        };
        v.push((
            "vertAlign".into(),
            format!("<w:vertAlign w:val=\"{val}\"/>"),
        ));
    }
    v.extend(flag("rtl", p.rtl)); // §17.3.2.30
    v.extend(flag("cs", p.complex)); // §17.3.2.7
    v.extend(flag("noProof", p.no_proof)); // §17.3.2.21
    if let Some(l) = &p.lang {
        v.extend(lang_item(l)); // §17.3.2.20
    }
    // Unknown children: w14 extensions keep their prefix so they sort after the
    // ECMA-376 children (`w14:shadow` is not `w:shadow`).
    v.extend(p.unknown.iter().map(|r| {
        let q = raw_qualified_name(&r.xml);
        let name = if q.starts_with("w14:") {
            q
        } else {
            raw_local_name(&r.xml)
        };
        (name, r.xml.to_string())
    }));
    if let Some(c) = &p.change {
        // §17.13.5.31 rPrChange holds a CT_RPrOriginal (no rPrChange of its own).
        let inner: Vec<(String, String)> = rpr_children(&c.old.without_revisions())
            .into_iter()
            .filter(|(n, _)| n != "rPrChange")
            .collect();
        v.push((
            "rPrChange".into(),
            format!(
                "<w:rPrChange{}><w:rPr>{}</w:rPr></w:rPrChange>",
                rev_attrs(&c.info),
                ordered(RPR_ORDER, inner)
            ),
        ));
    }
    v
}

fn tblpr_children(t: &TableProps) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    // §17.13.5.34 tblPrChange: the previous table properties.
    if let Some(ch) = &t.change {
        v.push((
            "tblPrChange".into(),
            format!(
                "<w:tblPrChange{}><w:tblPr>{}</w:tblPr></w:tblPrChange>",
                rev_attrs(&ch.info),
                ordered(TBLPR_ORDER, tblpr_children(&ch.old))
            ),
        ));
    }
    if let Some(s) = &t.style {
        v.push((
            "tblStyle".into(),
            format!("<w:tblStyle w:val=\"{}\"/>", escape(s)),
        ));
    }
    if let Some(w) = t.width {
        v.push(("tblW".into(), width_xml("tblW", w)));
    }
    if let Some(a) = t.align {
        v.push(("jc".into(), format!("<w:jc w:val=\"{}\"/>", jc(a))));
    }
    if let Some(i) = t.indent {
        v.push((
            "tblInd".into(),
            format!("<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", i.0),
        ));
    }
    if let Some(b) = &t.borders {
        v.push(("tblBorders".into(), borders_xml("tblBorders", b, false)));
    }
    if t.fixed_layout {
        v.push(("tblLayout".into(), "<w:tblLayout w:type=\"fixed\"/>".into()));
    }
    // ECMA-376 Part 1, §17.4.58 tblpPr (floating table position).
    if let Some(f) = &t.float {
        let mut x = format!(
            "<w:tblpPr w:leftFromText=\"{}\" w:rightFromText=\"{}\" w:topFromText=\"{}\" w:bottomFromText=\"{}\"",
            f.left_from_text.0, f.right_from_text.0, f.top_from_text.0, f.bottom_from_text.0
        );
        let mut opt = |name: &str, v: &Option<String>| {
            if let Some(v) = v {
                let _ = write!(x, " w:{name}=\"{}\"", escape(v));
            }
        };
        opt("vertAnchor", &f.vert_anchor);
        opt("horzAnchor", &f.horz_anchor);
        opt("tblpXSpec", &f.x_align);
        if f.x_align.is_none() {
            let _ = write!(x, " w:tblpX=\"{}\"", f.x.0);
        }
        if let Some(ya) = &f.y_align {
            let _ = write!(x, " w:tblpYSpec=\"{}\"", escape(ya));
        } else {
            let _ = write!(x, " w:tblpY=\"{}\"", f.y.0);
        }
        x.push_str("/>");
        v.push(("tblpPr".into(), x));
    }
    // ECMA-376 Part 1, §17.4.56 tblOverlap.
    if let Some(o) = &t.overlap {
        v.push((
            "tblOverlap".into(),
            format!("<w:tblOverlap w:val=\"{}\"/>", escape(o)),
        ));
    }
    // ECMA-376 Part 1, §17.4.63 tblCaption / §17.4.58 tblDescription (alt text).
    if let Some(c) = &t.caption {
        v.push((
            "tblCaption".into(),
            format!("<w:tblCaption w:val=\"{}\"/>", escape(c)),
        ));
    }
    if let Some(d) = &t.description {
        v.push((
            "tblDescription".into(),
            format!("<w:tblDescription w:val=\"{}\"/>", escape(d)),
        ));
    }
    if t.cell_margin.is_some() || t.cell_margin_vertical.is_some() {
        let (l, r) = t
            .cell_margin
            .unwrap_or((bo_model::Twips(108), bo_model::Twips(108)));
        // §17.4.42 tblCellMar: top, start/left, bottom, end/right in schema order.
        let mut x = String::from("<w:tblCellMar>");
        if let Some((top, _)) = t.cell_margin_vertical {
            let _ = write!(x, "<w:top w:w=\"{}\" w:type=\"dxa\"/>", top.0);
        }
        let _ = write!(x, "<w:left w:w=\"{}\" w:type=\"dxa\"/>", l.0);
        if let Some((_, bottom)) = t.cell_margin_vertical {
            let _ = write!(x, "<w:bottom w:w=\"{}\" w:type=\"dxa\"/>", bottom.0);
        }
        let _ = write!(
            x,
            "<w:right w:w=\"{}\" w:type=\"dxa\"/></w:tblCellMar>",
            r.0
        );
        v.push(("tblCellMar".into(), x));
    }
    v.extend(raw_items(&t.unknown));
    v
}

/// §17.5.2.29 sdt around paragraphs: each block-level start marker in the first of `blocks` opens
/// one before it.
fn open_block_controls(out: &mut String, blocks: &[Block], depth: &mut usize) {
    let Some(Block::Paragraph(p)) = blocks.first() else {
        return;
    };
    for (i, c) in p.runs.iter().flat_map(|r| &r.content).enumerate() {
        if let RunContent::ControlStart(cc) = c {
            if cc.block {
                let rich = plain_controls::block(cc, blocks, i);
                let pr = sdt_pr(rich.as_ref().unwrap_or(cc));
                let _ = write!(out, "<w:sdt>{pr}<w:sdtContent>");
                *depth += 1;
            }
        }
    }
}

/// Each block-level end marker in `b` closes an open control after it (an unmatched one is
/// dropped, so edits that remove a start marker still give well-formed XML).
fn close_block_controls(out: &mut String, b: &Block, depth: &mut usize) {
    let Block::Paragraph(p) = b else { return };
    for c in p.runs.iter().flat_map(|r| &r.content) {
        if matches!(c, RunContent::ControlEnd(true)) && *depth > 0 {
            out.push_str("</w:sdtContent></w:sdt>");
            *depth -= 1;
        }
    }
}

/// Close the controls still open at the end of a container.
fn close_all_block_controls(out: &mut String, depth: &mut usize) {
    for _ in 0..*depth {
        out.push_str("</w:sdtContent></w:sdt>");
    }
    *depth = 0;
}

/// §17.5.2.38 sdtPr: as read while the modelled fields are unchanged, else written from them.
fn sdt_pr(cc: &ContentControl) -> String {
    if let Some(xml) = &cc.props_xml {
        let mut read = crate::reader::parse_sdt_pr(xml, cc.block);
        read.props_xml.clone_from(&cc.props_xml);
        if read == *cc {
            return xml.clone();
        }
    }
    // Children of the source sdtPr this model does not hold (kept when it is rewritten).
    let kept = cc
        .props_xml
        .as_deref()
        .map(sdt_pr_unmodelled)
        .unwrap_or_default();
    let take = |names: &[&str]| -> String {
        kept.iter()
            .filter(|(n, _)| names.contains(&n.as_str()))
            .map(|(_, x)| x.as_str())
            .collect()
    };
    let mut s = String::from("<w:sdtPr>");
    // CT_SdtPr order (§17.5.2.38): rPr, alias, tag, id, lock, placeholder, temporary,
    // showingPlcHdr, dataBinding, label, tabIndex, then the kind.
    s.push_str(&take(&["w:rPr"]));
    if let Some(a) = &cc.alias {
        let _ = write!(s, "<w:alias w:val=\"{}\"/>", escape(a));
    }
    if let Some(t) = &cc.tag {
        let _ = write!(s, "<w:tag w:val=\"{}\"/>", escape(t));
    }
    if let Some(id) = cc.id {
        let _ = write!(s, "<w:id w:val=\"{id}\"/>");
    }
    if let Some(l) = &cc.lock {
        let _ = write!(s, "<w:lock w:val=\"{}\"/>", escape(l));
    }
    s.push_str(&take(&["w:placeholder"]));
    // §17.5.2 temporary.
    if cc.temporary {
        s.push_str("<w:temporary/>");
    }
    if cc.placeholder {
        s.push_str("<w:showingPlcHdr/>");
    }
    // §17.5.2.6 dataBinding; [MS-DOCX] w15:dataBinding for a repeating section.
    let repeating = cc.kind == ControlKind::RepeatingSection;
    if let Some(b) = &cc.data_binding {
        if repeating {
            let _ = write!(s, "<w15:dataBinding xmlns:w15=\"{W15}\"");
        } else {
            s.push_str("<w:dataBinding");
        }
        if !b.prefix_mappings.is_empty() {
            let _ = write!(s, " w:prefixMappings=\"{}\"", escape(&b.prefix_mappings));
        }
        let _ = write!(s, " w:xpath=\"{}\"", escape(&b.xpath));
        if let Some(id) = &b.store_item_id {
            let _ = write!(s, " w:storeItemID=\"{}\"", escape(id));
        }
        s.push_str("/>");
    }
    s.push_str(&take(&["w:label", "w:tabIndex"]));
    let list = |s: &mut String, items: &[(String, String)]| {
        for (d, v) in items {
            let _ = write!(
                s,
                "<w:listItem w:displayText=\"{}\" w:value=\"{}\"/>",
                escape(d),
                escape(v)
            );
        }
    };
    match &cc.kind {
        ControlKind::Text { multi_line } => {
            if *multi_line {
                s.push_str("<w:text w:multiLine=\"1\"/>");
            } else {
                s.push_str("<w:text/>");
            }
        }
        ControlKind::RichText | ControlKind::Other => {}
        ControlKind::Picture => s.push_str("<w:picture/>"),
        ControlKind::ComboBox(items) => {
            s.push_str("<w:comboBox>");
            list(&mut s, items);
            s.push_str("</w:comboBox>");
        }
        ControlKind::DropDown(items) => {
            s.push_str("<w:dropDownList>");
            list(&mut s, items);
            s.push_str("</w:dropDownList>");
        }
        ControlKind::Date {
            format,
            full_date,
            store_as,
            lid,
        } => {
            match full_date {
                Some(d) => {
                    let _ = write!(s, "<w:date w:fullDate=\"{}\">", escape(d));
                }
                None => s.push_str("<w:date>"),
            }
            // §17.5.2.40 storeMappedDataAs (written when known).
            let store = store_as.as_deref().map_or(String::new(), |v| {
                format!("<w:storeMappedDataAs w:val=\"{}\"/>", escape(v))
            });
            let _ = write!(
                s,
                "<w:dateFormat w:val=\"{}\"/><w:lid w:val=\"{}\"/>{store}<w:calendar w:val=\"gregorian\"/></w:date>",
                escape(format),
                escape(lid.as_deref().unwrap_or("vi-VN"))
            );
        }
        // [MS-DOCX] w14:checkbox.
        ControlKind::Checkbox { checked, on, off } => {
            let _ = write!(
                s,
                "<w14:checkbox xmlns:w14=\"{W14}\"><w14:checked w14:val=\"{}\"/><w14:checkedState w14:val=\"{:04X}\" w14:font=\"MS Gothic\"/><w14:uncheckedState w14:val=\"{:04X}\" w14:font=\"MS Gothic\"/></w14:checkbox>",
                u8::from(*checked),
                u32::from(*on),
                u32::from(*off)
            );
        }
        // [MS-DOCX] w15:repeatingSection.
        ControlKind::RepeatingSection => {
            let _ = write!(s, "<w15:repeatingSection xmlns:w15=\"{W15}\"/>");
        }
        // [MS-DOCX] w15:repeatingSectionItem.
        ControlKind::RepeatingSectionItem => {
            let _ = write!(s, "<w15:repeatingSectionItem xmlns:w15=\"{W15}\"/>");
        }
        ControlKind::Group => s.push_str("<w:group/>"),
        // §17.5.2 docPartList (building block gallery).
        ControlKind::Gallery { gallery, category } => {
            let _ = write!(
                s,
                "<w:docPartList><w:docPartGallery w:val=\"{}\"/>",
                escape(gallery)
            );
            if let Some(c) = category {
                let _ = write!(s, "<w:docPartCategory w:val=\"{}\"/>", escape(c));
            }
            s.push_str("</w:docPartList>");
        }
    }
    // [MS-DOCX] w15:color, w15:appearance.
    if let Some(c) = &cc.color {
        let _ = write!(
            s,
            "<w15:color xmlns:w15=\"{W15}\" w:val=\"{}\"/>",
            escape(c)
        );
    }
    if let Some(a) = &cc.appearance {
        let _ = write!(
            s,
            "<w15:appearance xmlns:w15=\"{W15}\" w15:val=\"{}\"/>",
            escape(a)
        );
    }
    for (n, x) in &kept {
        match n.as_str() {
            "w:rPr" | "w:placeholder" | "w:label" | "w:tabIndex" => {}
            "w15:dataBinding" if repeating => {}
            _ => s.push_str(x),
        }
    }
    s.push_str("</w:sdtPr>");
    s
}

/// Children of a source `w:sdtPr` that [`ContentControl`] does not model, as (qualified
/// name, XML): rPr, placeholder, temporary, label, tabIndex, the kind of an `Other` control
/// (citation, docPartObj, …) and extension elements other than w14:checkbox /
/// w15:repeatingSection.
fn sdt_pr_unmodelled(xml: &str) -> Vec<(String, String)> {
    const MODELLED: &[&str] = &[
        "w:alias",
        "w:tag",
        "w:id",
        "w:lock",
        "w:showingPlcHdr",
        "w:dataBinding",
        "w:text",
        "w:richText",
        "w:picture",
        "w:comboBox",
        "w:dropDownList",
        "w:date",
        "w:group",
        "w:temporary",
        "w:docPartList",
        "w15:color",
        "w15:appearance",
        "w14:checkbox",
        "w15:repeatingSection",
        "w15:repeatingSectionItem",
    ];
    let wrapped =
        format!("<x xmlns:w=\"{W_NS}\" xmlns:w14=\"{W14}\" xmlns:w15=\"{W15}\">{xml}</x>");
    let Ok(root) = bo_drawingml::dom::parse(wrapped.as_bytes(), "/sdtPr") else {
        return Vec::new();
    };
    let Some(pr) = root.elements().next() else {
        return Vec::new();
    };
    pr.elements()
        .filter(|e| !MODELLED.contains(&e.name.as_str()))
        .map(|e| {
            let mut x = String::new();
            bo_drawingml::dom::write_element(e, &mut x);
            (e.name.clone(), x)
        })
        .collect()
}

const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_docx;
    use bo_model::{
        Color, HalfPoints, NumRef, PageSetup, Paragraph, Run, Section, Style, StyleKind, Twips,
    };

    fn sample() -> Document {
        let bold = RunProps {
            bold: Some(true),
            size: Some(HalfPoints(28)),
            color: Some(Color {
                r: 0x1F,
                g: 0x4E,
                b: 0x99,
            }),
            ..Default::default()
        };
        let mut doc = Document {
            default_run: RunProps {
                font: Some("Times New Roman".into()),
                size: Some(HalfPoints(26)),
                ..Default::default()
            },
            default_para: ParaProps {
                space_after: Some(Twips(120)),
                ..Default::default()
            },
            ..Default::default()
        };
        let list = doc.numbering.add_simple_list(false);
        let mut h1 = Style::new("Heading1", "heading 1", StyleKind::Paragraph);
        h1.rpr.bold = Some(true);
        h1.rpr.size = Some(HalfPoints(32));
        doc.styles.styles.push(h1);
        doc.sections = vec![
            Section {
                headers: bo_model::HeaderFooter {
                    default: Some(vec![Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![Run {
                            props: RunProps::default(),
                            content: vec![RunContent::Field {
                                instr: "PAGE".into(),
                                cached: "1".into(),
                                locked: false,
                                codes: false,
                            }],
                        }],
                    ))]),
                    ..Default::default()
                },
                ..Section::new(vec![
                    Block::Paragraph(Paragraph::new(
                        ParaProps {
                            align: Some(Alignment::Center),
                            style: Some("Heading1".into()),
                            ..Default::default()
                        },
                        vec![Run::text("CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM", bold)],
                    )),
                    Block::Paragraph(Paragraph::new(
                        ParaProps {
                            num: Some(NumRef {
                                num_id: list,
                                ilvl: 0,
                            }),
                            ..Default::default()
                        },
                        vec![Run::text(
                            "liên kết",
                            RunProps {
                                link: Some("https://example.vn/a?b=1&c=2".into()),
                                ..Default::default()
                            },
                        )],
                    )),
                    Block::Table(Table::simple(2, 3, Twips(9000))),
                    // A section must end with a paragraph that carries its sectPr (§17.6.17).
                    Block::Paragraph(Paragraph::default()),
                ])
            },
            Section {
                page: PageSetup {
                    width: Twips(16_838),
                    height: Twips(11_906),
                    ..PageSetup::default()
                },
                ..Section::new(vec![Block::Paragraph(Paragraph::new(
                    ParaProps {
                        align: Some(Alignment::Justify),
                        indent_first_line: Some(Twips(567)),
                        line_spacing: Some(LineSpacing::Auto(360)),
                        page_break_before: Some(true),
                        ..Default::default()
                    },
                    vec![Run {
                        props: RunProps {
                            italic: Some(true),
                            underline: Some(bo_model::Underline::Single),
                            vert_align: Some(VertAlign::Superscript),
                            highlight: Color::from_highlight("yellow"),
                            ..Default::default()
                        },
                        content: vec![
                            RunContent::Text("Độc lập & <Tự do>".into()),
                            RunContent::Tab,
                            RunContent::LineBreak,
                            RunContent::PageBreak,
                        ],
                    }],
                ))])
            },
        ];
        doc
    }

    fn strip(mut d: Document) -> Document {
        fn blocks(v: &mut [Block]) {
            for b in v {
                match b {
                    Block::Paragraph(p) => p.src = None,
                    Block::Table(t) => {
                        t.src = None;
                        for r in &mut t.rows {
                            for c in &mut r.cells {
                                blocks(&mut c.blocks);
                            }
                        }
                    }
                    Block::Opaque(_) => {}
                }
            }
        }
        d.source = None;
        // Read from the default fonts.
        d.no_east_asian_default = false;
        // A new document is written in compatibility mode 15.
        if d.compat_mode == Some(15) {
            d.compat_mode = None;
        }
        // A new document gets settings.xml with the default tab stop (720 twips).
        if d.default_tab_stop == Some(Twips(720)) {
            d.default_tab_stop = None;
        }
        for s in &mut d.sections {
            s.src = None;
            blocks(&mut s.blocks);
            for set in [&mut s.headers, &mut s.footers] {
                for v in [&mut set.default, &mut set.first, &mut set.even]
                    .into_iter()
                    .flatten()
                {
                    blocks(v);
                }
            }
        }
        for st in &mut d.styles.styles {
            st.src = None;
        }
        d
    }

    #[test]
    fn linked_list_levels_and_start_overrides_round_trip() {
        // §17.9.23 pStyle on a level, the style's numPr, §17.9.26 startOverride.
        let mut doc = sample();
        let id = doc.numbering.nums[0].id;
        doc.numbering.abstracts[0].levels[0].pstyle = Some("Heading1".into());
        // §17.9.10 lvlRestart, §17.9.4 isLgl.
        if let Some(l) = doc.numbering.abstracts[0].levels.get_mut(1) {
            l.restart = Some(0);
            l.is_lgl = true;
        }
        // §17.9.20 numPicBullet, §17.9.9 lvlPicBulletId.
        let media = "/word/media/bullet.png".to_owned();
        doc.media
            .insert(media.clone(), std::sync::Arc::new(vec![1, 2, 3]));
        doc.numbering.abstracts[0].levels[0].picture = Some(Box::new(bo_model::PictureBullet {
            media,
            width: bo_model::Emu(152_400),
            height: bo_model::Emu(114_300),
        }));
        doc.numbering.nums.push(bo_model::Num {
            id: id + 1,
            abstract_id: doc.numbering.nums[0].abstract_id,
            start_overrides: vec![(0, 7)],
        });
        let h1 = doc
            .styles
            .styles
            .iter_mut()
            .find(|s| s.id == "Heading1")
            .unwrap();
        h1.ppr.num = Some(NumRef {
            num_id: id,
            ilvl: 0,
        });
        let bytes = write_docx(&doc).unwrap();
        let back = strip(read_docx(&bytes).unwrap());
        assert_eq!(back.numbering, doc.numbering);
        assert_eq!(back.styles, doc.styles);
        assert_eq!(back.media, doc.media);
        let pkg = Package::read(&bytes, &Limits::default()).unwrap();
        let xml = String::from_utf8(pkg.part("/word/numbering.xml").unwrap().data.clone()).unwrap();
        // CT_Lvl order: start, numFmt, (lvlRestart), pStyle, …, lvlText.
        let at = |s: &str| xml.find(s).unwrap();
        assert!(at("<w:numFmt") < at("<w:pStyle w:val=\"Heading1\"/>"));
        assert!(at("<w:pStyle w:val=\"Heading1\"/>") < at("<w:lvlText"));
        if doc.numbering.abstracts[0].levels.len() > 1 {
            assert!(at("<w:lvlRestart w:val=\"0\"/>") < at("<w:isLgl/>"));
        }
        assert!(xml.contains("<w:startOverride w:val=\"7\"/>"));
    }

    #[test]
    fn write_then_read_is_identity() {
        let doc = sample();
        let bytes = write_docx(&doc).unwrap();
        let back = strip(read_docx(&bytes).unwrap());
        for (a, b) in back.sections.iter().zip(&doc.sections) {
            for (x, y) in a.blocks.iter().zip(&b.blocks) {
                assert_eq!(x, y);
            }
            assert_eq!(a.headers, b.headers);
            assert_eq!(a.page, b.page);
        }
        assert_eq!(back.styles, doc.styles);
        assert_eq!(back.numbering, doc.numbering);
        assert_eq!(back.default_run, doc.default_run);
        assert_eq!(back.default_para, doc.default_para);
        assert_eq!(back.footnotes, doc.footnotes);
        assert_eq!(back.media.len(), doc.media.len());
        assert_eq!(back.even_and_odd_headers, doc.even_and_odd_headers);
        assert_eq!(back.default_tab_stop, doc.default_tab_stop);
        assert_eq!(back.sections.len(), doc.sections.len());
        for (a, b) in back.sections.iter().zip(&doc.sections) {
            assert_eq!(a, b);
        }
        assert_eq!(back, doc);
    }

    #[test]
    fn unchanged_document_round_trips_byte_identical_parts() {
        let bytes = write_docx(&sample()).unwrap();
        let doc = read_docx(&bytes).unwrap();
        let again = write_docx(&doc).unwrap();
        let a = Package::read(&bytes, &Limits::default()).unwrap();
        let b = Package::read(&again, &Limits::default()).unwrap();
        for p in a.parts() {
            assert_eq!(
                b.part(&p.name).map(|x| &x.data),
                Some(&p.data),
                "part {} changed",
                p.name
            );
        }
    }

    #[test]
    fn editing_one_paragraph_keeps_others_verbatim() {
        let bytes = write_docx(&sample()).unwrap();
        let mut doc = read_docx(&bytes).unwrap();
        let orig_second = match &doc.sections[0].blocks[1] {
            Block::Paragraph(p) => p.src.clone().unwrap().xml,
            _ => panic!(),
        };
        let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else {
            panic!()
        };
        p.runs[0].content = vec![RunContent::Text("ĐÃ SỬA".into())];
        let out = write_docx(&doc).unwrap();
        let pkg = Package::read(&out, &Limits::default()).unwrap();
        let xml = String::from_utf8(pkg.part("/word/document.xml").unwrap().data.clone()).unwrap();
        assert!(xml.contains("ĐÃ SỬA"));
        assert!(xml.contains(orig_second.as_ref()));
        assert_eq!(
            read_docx(&out).unwrap().plain_text().lines().next(),
            Some("ĐÃ SỬA")
        );
    }

    #[test]
    fn roots_declare_what_the_content_uses() {
        let of = |xml: &str, body: &str| ignorable_ext(xml, "w:hdr", body);
        let root = "<w:hdr xmlns:w=\"w\">";
        assert_eq!(of(root, "<w:p/>"), root);
        let math = of(root, "<w:p><m:oMath/></w:p>");
        assert_eq!(math, format!("<w:hdr xmlns:m=\"{M_NS}\" xmlns:w=\"w\">"));
        assert_eq!(of(&math, "<m:oMath/>"), math);
        let id = of(root, "<w:p w14:paraId=\"1\"/>");
        assert!(id.contains(&format!("xmlns:w14=\"{W14_NS}\"")), "{id}");
        assert!(id.contains("mc:Ignorable=\"w14\""), "{id}");
    }

    #[test]
    fn schema_order_of_unknown_children() {
        let items = vec![
            ("jc".to_owned(), "<w:jc/>".to_owned()),
            ("keepNext".to_owned(), "<w:keepNext/>".to_owned()),
            ("bidi".to_owned(), raw_local_name("<w:bidi/>")),
        ];
        let s = ordered(PPR_ORDER, items);
        assert!(s.starts_with("<w:keepNext/>"));
        assert_eq!(
            raw_local_name("  <w14:textOutline w14:w=\"1\">"),
            "textOutline"
        );
    }
}
