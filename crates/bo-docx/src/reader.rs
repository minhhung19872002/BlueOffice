//! `.docx` → `bo_model::Document` (ECMA-376 Part 1, §17 WordprocessingML).
//!
//! Every block and property container records its source XML so the writer can
//! reproduce unchanged content byte-for-byte (ADR-0005).

use crate::{DocxError, Result};
use bo_model::custom_xml::DataBinding;
use bo_model::picture::RemovedBackground;
use bo_model::slide::Theme;
use bo_model::table_style::{TablePart, TablePartKind};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
use bo_model::{
    fingerprint, AbstractNum, Alignment, Anchor, Block, Border, Borders, Cell, CellMerge,
    CellProps, CellPropsChange, CellVAlign, Color, ColumnDef, Columns, Comment, ContentControl,
    ControlKind, Document, DropCap, Emu, FrameProps, GridChange, HalfPoints, HeaderFooter,
    HeightRule, Image, Lang, Level, LineNumberRestart, LineNumbering, LineSpacing, NotePos,
    NoteProps, NoteRestart, Num, NumFormat, NumRef, NumStyleLink, Numbering, PageBorder,
    PageBorderDisplay, PageBorders, ParaProps, ParaPropsChange, Paragraph, Raw, RevMark,
    RevisionInfo, Row, RowPropsChange, Run, RunContent, RunProps, RunPropsChange, Section,
    SectionBreak, SourcePackage, Style, StyleKind, StyleSheet, TabAlign, TabLeader, TabStop, Table,
    TableFloat, TableProps, TablePropsChange, TableWidth, TextDirection, ThemeFonts, Twips,
    Underline, VMerge, VertAlign, Wrap, WrapText,
};
use bo_opc::xml::{attr, unescape, XmlReader};
use bo_opc::{Limits, Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT, REL_STYLES};
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Deepest XML level at which a content control (§17.5.2), `customXml` (§17.5.1) or `smartTag`
/// wrapper is still read. Each wrapper level recurses through the block / run readers, whose
/// frames are large in unoptimised builds (~16 KiB per nested control measured on a 2 MiB
/// thread); without this bound 120 nested controls overflow the stack before the generic XML
/// depth limit (`bo_opc::xml::MAX_DEPTH`) is reached. Real documents nest a handful.
const MAX_WRAPPER_DEPTH: usize = 96;

/// ECMA-376 Part 1, §14.2.7 theme part relationship.
const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const REL_NUMBERING: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_SETTINGS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const REL_FONT_TABLE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable";
const REL_FOOTNOTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";
const REL_ENDNOTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes";
pub(crate) const REL_COMMENTS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
/// [MS-DOCX] §2.2.x commentsExtended part relationship.
pub(crate) const REL_COMMENTS_EXT: &str =
    "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
/// [MS-DOCX] commentsIds part relationship.
pub(crate) const REL_COMMENTS_IDS: &str =
    "http://schemas.microsoft.com/office/2016/09/relationships/commentsIds";

pub(crate) mod glossary;

/// Parsing context for one source part (relationships are part-relative).
struct Ctx<'p> {
    pkg: &'p Package,
    part: String,
    rels: HashMap<String, Relationship>,
    /// Document theme (colours of shapes, theme fonts).
    theme: Option<Arc<Theme>>,
    /// Styles of the document, for the text of shape groups.
    text: Arc<crate::group_text::TextStyles>,
}

impl<'p> Ctx<'p> {
    fn new(pkg: &'p Package, part: &str) -> Result<Self> {
        let rels = pkg
            .relationships(part)?
            .into_iter()
            .map(|r| (r.id.clone(), r))
            .collect();
        Ok(Ctx {
            pkg,
            part: part.to_owned(),
            rels,
            theme: None,
            text: Arc::default(),
        })
    }

    /// Absolute part name of an internal relationship target.
    fn target(&self, id: &str) -> Option<String> {
        let r = self.rels.get(id)?;
        if r.mode == TargetMode::External {
            return None;
        }
        Some(bo_opc::resolve_target(&self.part, &r.target))
    }

    fn external(&self, id: &str) -> Option<String> {
        self.rels.get(id).map(|r| r.target.clone())
    }
}

/// Read a `.docx` file into the document model.
pub fn read_docx(bytes: &[u8]) -> Result<Document> {
    let pkg = Package::read(bytes, &Limits::default())?;
    let main = pkg
        .related_part("/", REL_OFFICE_DOCUMENT)?
        .ok_or(DocxError::NoMainDocument)?;
    let main_part = pkg.part(&main).ok_or(DocxError::NoMainDocument)?;
    let mut ctx = Ctx::new(&pkg, &main)?;
    let mut doc = Document::default();
    // Without one, drawings have the colours the reference word processor gives them.
    let theme = read_theme(&pkg, &main, &mut doc);
    ctx.theme = Some(theme.unwrap_or_else(|| Arc::new(bo_drawingml::theme::plain_theme())));
    crate::textfx::set_theme(ctx.theme.clone());
    if let Some(p) = pkg
        .related_part(&main, REL_STYLES)?
        .and_then(|n| pkg.part(&n))
    {
        read_styles(&p.data, &p.name, &mut doc)?;
    }
    ctx.text = Arc::new(crate::group_text::TextStyles::of(&doc));
    if let Some(p) = pkg
        .related_part(&main, REL_NUMBERING)?
        .and_then(|n| pkg.part(&n))
    {
        doc.numbering = read_numbering(&p.data, &p.name)?;
        bullet_pictures(&pkg, &p.name, &mut doc)?;
    }
    let mut named = Vec::new();
    if let Some(p) = pkg
        .related_part(&main, REL_SETTINGS)?
        .and_then(|n| pkg.part(&n))
    {
        read_settings(&p.data, &p.name, &mut doc)?;
        named = named_footnotes(&p.data, &p.name)?;
    }
    doc.no_east_asian_default = !east_asian_default(&pkg, &main, &doc)?;
    // A file that names no compatibility mode is laid out as an older one.
    doc.compat_mode.get_or_insert(0);
    let mut media = BTreeMap::new();
    for (rel, notes) in [(REL_FOOTNOTES, true), (REL_ENDNOTES, false)] {
        if let Some(name) = pkg.related_part(&main, rel)? {
            if let Some(p) = pkg.part(&name) {
                let mut nctx = Ctx::new(&pkg, &name)?;
                nctx.theme.clone_from(&ctx.theme);
                nctx.text = Arc::clone(&ctx.text);
                let (map, notice, separator) = read_notes(&p.data, &nctx, &mut media)?;
                if notes {
                    doc.footnotes = map;
                    // A separator the settings do not name is not used: the reference shows a
                    // plain one, a single line without space (measured, layout round 20).
                    doc.note_separator = Some(Box::new(match separator {
                        Some((id, own)) if named.contains(&id) => {
                            Paragraph::new(own.props, Vec::new())
                        }
                        _ => plain_separator(),
                    }));
                    doc.continuation_notice = notice.filter(|b| {
                        b.iter()
                            .any(|b| b.as_paragraph().is_none_or(|p| !p.plain_text().is_empty()))
                    });
                } else {
                    doc.endnotes = map;
                }
            }
        }
    }
    let mut comments_root = None;
    let mut comments_ids = false;
    if let Some(name) = pkg.related_part(&main, REL_COMMENTS)? {
        if let Some(p) = pkg.part(&name) {
            let mut cctx = Ctx::new(&pkg, &name)?;
            cctx.theme.clone_from(&ctx.theme);
            cctx.text = Arc::clone(&ctx.text);
            let (root, list) = read_comments(&p.data, &cctx, &mut media)?;
            comments_root = Some(root);
            doc.comments = list;
        }
    }
    if let Some(p) = pkg
        .related_part(&main, REL_COMMENTS_EXT)?
        .and_then(|n| pkg.part(&n))
    {
        read_comments_ext(&p.data, &p.name, &mut doc.comments)?;
    }
    if let Some(p) = pkg
        .related_part(&main, REL_COMMENTS_IDS)?
        .and_then(|n| pkg.part(&n))
    {
        comments_ids = true;
        read_comments_ids(&p.data, &p.name, &mut doc.comments)?;
    }
    // BlueOffice comment tasks part (CORE-COMMENT-001).
    if let Some(p) = pkg
        .related_part(&main, crate::mentions::REL_TASKS)?
        .and_then(|n| pkg.part(&n))
    {
        crate::mentions::read_tasks(&p.data, &mut doc.comments);
    }
    // Round 22: style shortcut keys saved in the document ([MS-DOCX] keymap part).
    if let Some(p) = pkg
        .related_part(&main, crate::keymap::REL_KEYMAP)?
        .and_then(|n| pkg.part(&n))
    {
        doc.design.key_map = crate::keymap::read(&p.data);
    }
    let (prefix, suffix) = read_body(&main_part.data, &ctx, &mut doc, &mut media)?;
    // §17.12 glossary document: the building blocks of the document / template.
    if let Some(name) = pkg.related_part(&main, glossary::REL_GLOSSARY)? {
        doc.glossary =
            glossary::read_glossary(&pkg, &name, ctx.theme.as_ref(), &mut media)?.map(Arc::new);
    }
    // The pictures of list bullets are there already.
    doc.media.extend(media);
    // §15.2.4 custom XML parts; bound content controls show their nodes (§17.5.2.6).
    doc.custom_xml = crate::custom_xml::read_parts(&pkg, &main)?;
    let custom_xml = doc.custom_xml.clone();
    bo_model::custom_xml::binding::sync(
        &mut doc,
        bo_model::custom_xml::binding::SyncMode::FromParts,
        true,
    );
    // Signed signature lines (ECMA-376 Part 2, §12; [MS-OFFCRYPTO] SignatureInfoV1).
    let line_sigs = crate::sigline::line_signatures(&pkg);
    if !line_sigs.is_empty() {
        crate::sigline::apply_signatures(&mut doc, &line_sigs);
    }
    // A stored colour that is not the theme's (the theme was changed by another program).
    doc.refresh_theme_colors_read();
    doc.source = Some(Arc::new(SourcePackage {
        bytes: Arc::new(bytes.to_vec()),
        main_part: main,
        body_prefix: prefix,
        body_suffix: suffix,
        styles_fingerprint: styles_fingerprint(&doc),
        numbering_fingerprint: fingerprint(&doc.numbering),
        comments_fingerprint: fingerprint(&doc.comments),
        comments_root,
        comments_ids,
        notes_fingerprint: crate::writer::notes_fingerprint(&doc),
        even_and_odd_headers: doc.even_and_odd_headers,
        background: doc.design.background,
        background_theme: doc.design.background_theme.clone(),
        background_fill: doc.design.background_fill.clone(),
        display_background_shape: doc.design.display_background_shape,
        borders_do_not_surround: (
            doc.design.borders_do_not_surround_header,
            doc.design.borders_do_not_surround_footer,
        ),
        do_not_shade_form_data: doc.design.do_not_shade_form_data,
        math: doc.design.math.clone(),
        merge_kind: doc.design.merge_kind,
        protection: doc.protection.clone(),
        hyphenation: doc.hyphenation,
        track_revisions: doc.track_revisions,
        custom_xml,
        pages: doc.pages,
        default_tab_stop: doc.default_tab_stop,
    }));
    crate::textfx::set_theme(None);
    Ok(doc)
}

/// `w14:paraId` of a paragraph's start tag ([MS-DOCX] §2.6.x paraId).
pub(crate) fn para_id_of(p: &Paragraph) -> Option<String> {
    let xml = &p.src.as_ref()?.xml;
    let tag = &xml[..xml.find('>')?];
    let i = tag.find(":paraId=\"")? + ":paraId=\"".len();
    let rest = &tag[i..];
    Some(rest[..rest.find('"')?].to_owned())
}

/// ECMA-376 Part 1, §17.13.4.6 comments. Returns the root start tag and the comments.
fn read_comments(
    data: &[u8],
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<(String, Vec<Comment>)> {
    let mut r = XmlReader::new(data, &ctx.part);
    let mut out = Vec::new();
    let mut root = String::new();
    loop {
        match r.read()? {
            Event::Start(e) => match name(&e) {
                // §17.13.4.2 comment
                b"comment" => {
                    let mut c = Comment {
                        id: int(&e, b"id").unwrap_or(0) as i32,
                        author: attr(&e, b"author").unwrap_or_default(),
                        initials: attr(&e, b"initials"),
                        date: attr(&e, b"date"),
                        ..Comment::default()
                    };
                    c.blocks = read_blocks(&mut r, ctx, media, &mut None)?;
                    c.para_id = c
                        .blocks
                        .iter()
                        .rev()
                        .find_map(Block::as_paragraph)
                        .and_then(para_id_of);
                    crate::story_end::close(&mut c.blocks);
                    out.push(c);
                }
                b"comments" => root = r.slice(0, r.pos()),
                _ => r.skip_element()?,
            },
            Event::Empty(e) if name(&e) == b"comments" => {
                root = r.slice(0, r.pos());
                root.truncate(root.trim_end().trim_end_matches("/>").len());
                root.push('>');
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((root, out))
}

/// [MS-DOCX] §2.5.2 `w15:commentsEx`: threading (`paraIdParent`) and the done flag.
fn read_comments_ext(data: &[u8], part: &str, comments: &mut [Comment]) -> Result<()> {
    let mut r = XmlReader::new(data, part);
    loop {
        match r.read()? {
            Event::Start(e) | Event::Empty(e) if name(&e) == b"commentEx" => {
                let Some(pid) = attr(&e, b"paraId") else {
                    continue;
                };
                if let Some(c) = comments
                    .iter_mut()
                    .find(|c| c.para_id.as_deref() == Some(pid.as_str()))
                {
                    c.parent_para_id = attr(&e, b"paraIdParent");
                    c.done = matches!(attr(&e, b"done").as_deref(), Some("1" | "true"));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

/// [MS-DOCX] `w16cid:commentsIds`: durable comment ids.
fn read_comments_ids(data: &[u8], part: &str, comments: &mut [Comment]) -> Result<()> {
    let mut r = XmlReader::new(data, part);
    loop {
        match r.read()? {
            Event::Start(e) | Event::Empty(e) if name(&e) == b"commentId" => {
                let Some(pid) = attr(&e, b"paraId") else {
                    continue;
                };
                if let Some(c) = comments
                    .iter_mut()
                    .find(|c| c.para_id.as_deref() == Some(pid.as_str()))
                {
                    c.durable_id = attr(&e, b"durableId");
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

/// Fingerprint of everything written to `styles.xml`.
pub(crate) fn styles_fingerprint(doc: &Document) -> u64 {
    fingerprint(&(&doc.styles, &doc.default_run, &doc.default_para))
}

/// Visit the children of the element whose `Start` was just read. The callback
/// receives the child, whether it is a `Start` (must be consumed or return
/// `false` to have it skipped) and its start offset.
fn children<'a, F>(r: &mut XmlReader<'a>, mut f: F) -> Result<()>
where
    F: FnMut(&mut XmlReader<'a>, &BytesStart<'a>, bool, usize) -> Result<bool>,
{
    let end = r.depth() - 1;
    loop {
        let before = r.pos();
        match r.read()? {
            Event::Start(e) => {
                if !f(r, &e, true, before)? {
                    r.skip_element()?;
                }
            }
            Event::Empty(e) => {
                f(r, &e, false, before)?;
            }
            Event::End(_) if r.depth() == end => return Ok(()),
            Event::Eof => return Err(r.err("unexpected end of document").into()),
            _ => {}
        }
    }
}

/// Consume (if needed) and capture the current child as raw XML.
fn capture(r: &mut XmlReader<'_>, is_start: bool, before: usize) -> Result<Raw> {
    if is_start {
        r.skip_element()?;
    }
    Ok(Raw::new(r.slice(before, r.pos()), 0))
}

fn name<'e>(e: &'e BytesStart<'_>) -> &'e [u8] {
    e.local_name().into_inner().as_bytes()
}

fn on_off(e: &BytesStart<'_>) -> bool {
    // §17.17.4 ST_OnOff: absent val means true.
    !matches!(attr(e, b"val").as_deref(), Some("0" | "false" | "off"))
}

/// An `ST_OnOff` attribute value (§17.17.4).
fn on_off_value(v: &str) -> bool {
    !matches!(v, "0" | "false" | "off")
}

/// One child of §22.1.2.62 mathPr.
fn math_setting(m: &mut bo_model::MathSettings, name: &[u8], e: &BytesStart<'_>) {
    let word = |to: &mut String| {
        if let Some(v) = attr(e, b"val") {
            *to = v;
        }
    };
    let length = |to: &mut Twips| {
        if let Some(v) = twips(e, b"val") {
            *to = v;
        }
    };
    match name {
        b"mathFont" => word(&mut m.font),
        b"brkBin" => word(&mut m.break_bin),
        b"brkBinSub" => word(&mut m.break_bin_sub),
        b"smallFrac" => m.small_frac = on_off(e),
        b"dispDef" => m.display_defaults = on_off(e),
        b"lMargin" => length(&mut m.left_margin),
        b"rMargin" => length(&mut m.right_margin),
        b"defJc" => word(&mut m.justify),
        b"wrapIndent" => length(&mut m.wrap_indent),
        b"wrapRight" => m.wrap_right = on_off(e),
        b"intLim" => word(&mut m.int_limits),
        b"naryLim" => word(&mut m.nary_limits),
        _ => {}
    }
}

fn twips(e: &BytesStart<'_>, a: &[u8]) -> Option<Twips> {
    attr(e, a)
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| measure(v as i64))
}

/// The first number of a list level (§17.9.25 start, §17.9.26 startOverride), held to a range
/// that can be counted up from (Word accepts 0 to 32 767).
fn first_number(e: &BytesStart<'_>) -> i32 {
    int(e, b"val")
        .unwrap_or(1)
        .clamp(-MAX_MAGNITUDE, MAX_MAGNITUDE) as i32
}

/// Largest number kept; in twips over 17 m (Word accepts 31 680). Larger values only
/// come from damaged files, and sums of them would not fit an `i32`.
const MAX_MAGNITUDE: i64 = 1_000_000;

fn measure(v: i64) -> Twips {
    Twips(v.clamp(-MAX_MAGNITUDE, MAX_MAGNITUDE) as i32)
}

fn int(e: &BytesStart<'_>, a: &[u8]) -> Option<i64> {
    attr(e, a)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| v as i64)
}

fn color_attr(e: &BytesStart<'_>, a: &[u8]) -> Option<Color> {
    attr(e, a).as_deref().and_then(Color::from_hex)
}

/// A theme colour from attributes such as `themeColor`, `themeTint`, `themeShade` or
/// `themeFill`, … (§17.18.97 ST_ThemeColor, §17.18.38 ST_UcharHexNumber).
fn theme_attr(e: &BytesStart<'_>, names: [&[u8]; 3]) -> Option<bo_model::ThemeColorRef> {
    let byte = |a: &[u8]| attr(e, a).and_then(|v| u8::from_str_radix(&v, 16).ok());
    attr(e, names[0]).map(|name| bo_model::ThemeColorRef {
        name,
        tint: byte(names[1]),
        shade: byte(names[2]),
    })
}

const THEME_COLOR: [&[u8]; 3] = [b"themeColor", b"themeTint", b"themeShade"];
const THEME_FILL: [&[u8]; 3] = [b"themeFill", b"themeFillTint", b"themeFillShade"];

fn align(v: Option<&str>) -> Option<Alignment> {
    match v? {
        "center" => Some(Alignment::Center),
        "right" | "end" => Some(Alignment::Right),
        "distribute" => Some(Alignment::Distribute),
        "both" | "lowKashida" | "mediumKashida" | "highKashida" | "thaiDistribute" => {
            Some(Alignment::Justify)
        }
        "left" | "start" => Some(Alignment::Left),
        _ => None,
    }
}

/// Fonts taken for East Asian ones whatever the font table says.
const EAST_ASIAN_FONTS: [&str; 6] = [
    "SimSun",
    "宋体",
    "MS Mincho",
    "MS Gothic",
    "PMingLiU",
    "Batang",
];

/// Fonts of East Asian text the reference knows once a text uses them; the font table, when it
/// names them, goes first (measured with 24 files opened in order, layout round 18).
const EAST_ASIAN_TEXT_FONTS: [&str; 36] = [
    "Yu Gothic",
    "Yu Gothic UI",
    "Yu Mincho",
    "游ゴシック",
    "游明朝",
    "Meiryo",
    "メイリオ",
    "MS PGothic",
    "MS PMincho",
    "MS UI Gothic",
    "ＭＳ ゴシック",
    "ＭＳ 明朝",
    "ＭＳ Ｐゴシック",
    "ＭＳ Ｐ明朝",
    "Microsoft YaHei",
    "Microsoft YaHei UI",
    "微软雅黑",
    "DengXian",
    "等线",
    "NSimSun",
    "新宋体",
    "SimHei",
    "黑体",
    "KaiTi",
    "楷体",
    "FangSong",
    "仿宋",
    "Microsoft JhengHei",
    "微軟正黑體",
    "MingLiU",
    "新細明體",
    "Malgun Gothic",
    "맑은 고딕",
    "Gulim",
    "Dotum",
    "바탕",
];

/// Whether the default East Asian font (§17.7.5.1 docDefaults) is a theme font, one of
/// [`EAST_ASIAN_FONTS`] or has an East Asian character set in the font table (§17.8.3.2
/// charset) or, without an entry there, is one of [`EAST_ASIAN_TEXT_FONTS`]. Measured with 47
/// files, layout round 18; the fonts of styles and runs do not count.
fn east_asian_default(pkg: &Package, main: &str, doc: &Document) -> Result<bool> {
    if doc.default_run.theme_east_asia.is_some() {
        return Ok(true);
    }
    let Some(font) = doc.default_run.font_east_asia.as_deref() else {
        return Ok(false);
    };
    if EAST_ASIAN_FONTS
        .iter()
        .any(|f| f.eq_ignore_ascii_case(font))
    {
        return Ok(true);
    }
    let known = EAST_ASIAN_TEXT_FONTS
        .iter()
        .any(|f| f.eq_ignore_ascii_case(font));
    let Some(p) = pkg
        .related_part(main, REL_FONT_TABLE)?
        .and_then(|n| pkg.part(&n))
    else {
        return Ok(known);
    };
    let mut r = XmlReader::new(&p.data, &p.name);
    let mut here = false;
    loop {
        match r.read()? {
            Event::Start(e) | Event::Empty(e) => match name(&e) {
                // §17.8.3.10 font
                b"font" => {
                    here = attr(&e, b"name").is_some_and(|n| n.eq_ignore_ascii_case(font));
                }
                // Shift JIS, Hangul, Johab, GB 2312, Big5.
                b"charset" if here => {
                    let set = attr(&e, b"val").unwrap_or_default();
                    return Ok(["80", "81", "82", "86", "88"].contains(&set.as_str()));
                }
                _ => {}
            },
            Event::Eof => return Ok(known),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- styles

/// ECMA-376 Part 1, §17.7 Styles.
fn read_styles(data: &[u8], part: &str, doc: &mut Document) -> Result<()> {
    let mut r = XmlReader::new(data, part);
    let mut sheet = StyleSheet::default();
    loop {
        let before = r.pos();
        match r.read()? {
            Event::Start(e) => match name(&e) {
                // §17.7.5.1 docDefaults
                b"docDefaults" => children(&mut r, |r, e, s, _| {
                    if !s {
                        return Ok(true);
                    }
                    match name(e) {
                        b"rPrDefault" => {
                            children(r, |r, e, s, _| {
                                if s && name(e) == b"rPr" {
                                    doc.default_run = read_rpr(r)?;
                                    return Ok(true);
                                }
                                Ok(!s)
                            })?;
                            Ok(true)
                        }
                        b"pPrDefault" => {
                            children(r, |r, e, s, _| {
                                if s && name(e) == b"pPr" {
                                    doc.default_para = read_ppr(r, None)?;
                                    return Ok(true);
                                }
                                Ok(!s)
                            })?;
                            Ok(true)
                        }
                        _ => Ok(false),
                    }
                })?,
                // §17.7.4.5 latentStyles
                b"latentStyles" => {
                    sheet.latent = Some(capture(&mut r, true, before)?);
                }
                // §17.7.4.17 style
                b"style" => {
                    let st = read_style(&mut r, &e, before)?;
                    sheet.styles.push(st);
                }
                b"styles" => {}
                _ => r.skip_element()?,
            },
            Event::Eof => break,
            _ => {}
        }
    }
    doc.styles = sheet;
    Ok(())
}

fn read_style<'a>(r: &mut XmlReader<'a>, e: &BytesStart<'a>, before: usize) -> Result<Style> {
    let kind = match attr(e, b"type").as_deref() {
        Some("character") => StyleKind::Character,
        Some("table") => StyleKind::Table,
        Some("numbering") => StyleKind::Numbering,
        _ => StyleKind::Paragraph,
    };
    let id = attr(e, b"styleId").unwrap_or_default();
    let mut st = Style::new(&id, &id, kind);
    st.quick = false;
    st.is_default = attr(e, b"default").is_some_and(|v| v == "1" || v == "true");
    st.custom = attr(e, b"customStyle").is_some_and(|v| on_off_value(&v));
    children(r, |r, e, s, at| {
        match name(e) {
            b"name" => st.name = attr(e, b"val").unwrap_or_default(),
            b"basedOn" => st.based_on = attr(e, b"val"),
            b"next" => st.next = attr(e, b"val"),
            b"link" => st.linked = attr(e, b"val"),
            b"qFormat" => st.quick = on_off(e),
            // §17.7.4.19 uiPriority, §17.7.4.16 semiHidden, §17.7.4.20 unhideWhenUsed,
            // §17.7.4.4 hidden, §17.7.4.2 autoRedefine.
            b"uiPriority" => st.ui_priority = int(e, b"val").map(|v| v as u32),
            b"semiHidden" => st.semi_hidden = on_off(e),
            b"unhideWhenUsed" => st.unhide_when_used = on_off(e),
            b"hidden" => st.hidden = on_off(e),
            b"autoRedefine" => st.auto_redefine = on_off(e),
            b"pPr" if s => {
                st.ppr = read_ppr(r, None)?;
                return Ok(true);
            }
            b"rPr" if s => {
                st.rpr = read_rpr(r)?;
                return Ok(true);
            }
            b"tblPr" if s => {
                st.tblpr = Some(read_tblpr(r)?);
                return Ok(true);
            }
            // §17.7.6.6 tblStylePr: read for the layout, kept verbatim for the round trip.
            b"tblStylePr" if s => {
                let kind = attr(e, b"type").as_deref().and_then(TablePartKind::parse);
                let mut part = TablePart::new(kind.unwrap_or(TablePartKind::Whole));
                children(r, |r, e, s, _| {
                    match name(e) {
                        b"pPr" if s => part.ppr = read_ppr(r, None)?,
                        b"rPr" if s => part.rpr = read_rpr(r)?,
                        b"tcPr" if s => part.cell = read_tcpr(r)?,
                        _ => return Ok(!s),
                    }
                    Ok(true)
                })?;
                if kind.is_some() {
                    st.table_parts.push(part);
                }
                st.extra.push(Raw::new(r.slice(at, r.pos()), 0));
                return Ok(true);
            }
            // The cells of the whole table.
            b"tcPr" if s => {
                let mut part = TablePart::new(TablePartKind::Whole);
                part.cell = read_tcpr(r)?;
                st.table_parts.push(part);
                st.extra.push(Raw::new(r.slice(at, r.pos()), 0));
                return Ok(true);
            }
            b"pPr" | b"rPr" | b"tblPr" => {}
            // Anything else (aliases, locked, rsid, trPr, …) verbatim.
            _ => {
                st.extra.push(capture(r, s, at)?);
                return Ok(true);
            }
        }
        Ok(!s)
    })?;
    let fp = st.content_fingerprint();
    st.src = Some(Raw::new(r.slice(before, r.pos()), fp));
    Ok(st)
}

/// One part of a table style read again from its verbatim XML (`w:tblStylePr`, or the
/// style's own `w:tcPr`), with the children the model does not hold (`w:tblPr`, `w:trPr`).
/// `None`: a part of an unknown type.
pub(crate) fn reread_table_part(xml: &str) -> Option<(TablePart, Vec<(String, String)>)> {
    let mut r = XmlReader::new(xml.as_bytes(), "styles");
    let mut others = Vec::new();
    let part = loop {
        match r.read().ok()? {
            Event::Start(e) if name(&e) == b"tcPr" => {
                let mut part = TablePart::new(TablePartKind::Whole);
                part.cell = read_tcpr(&mut r).ok()?;
                break part;
            }
            Event::Start(e) if name(&e) == b"tblStylePr" => {
                let kind = attr(&e, b"type")
                    .as_deref()
                    .and_then(TablePartKind::parse)?;
                let mut part = TablePart::new(kind);
                children(&mut r, |r, e, s, at| {
                    match name(e) {
                        b"pPr" if s => part.ppr = read_ppr(r, None)?,
                        b"rPr" if s => part.rpr = read_rpr(r)?,
                        b"tcPr" if s => part.cell = read_tcpr(r)?,
                        n => {
                            let n = String::from_utf8_lossy(n).into_owned();
                            others.push((n, capture(r, s, at)?.xml.to_string()));
                        }
                    }
                    Ok(true)
                })
                .ok()?;
                break part;
            }
            Event::Eof => return None,
            _ => {}
        }
    };
    Some((part, others))
}

// ---------------------------------------------------------------- numbering

/// Names the media of the picture bullets (read as relationship ids of the numbering part)
/// and keeps their data; a bullet without its picture shows its text.
fn bullet_pictures(pkg: &Package, part: &str, doc: &mut Document) -> Result<()> {
    let levels = doc
        .numbering
        .abstracts
        .iter_mut()
        .flat_map(|a| &mut a.levels);
    let mut levels = levels.filter(|l| l.picture.is_some()).peekable();
    if levels.peek().is_none() {
        return Ok(());
    }
    let rels = pkg.relationships(part)?;
    for l in levels {
        let found = l.picture.as_ref().and_then(|p| {
            let r = rels.iter().find(|r| r.id == p.media)?;
            let name = (r.mode == TargetMode::Internal)
                .then(|| bo_opc::resolve_target(part, &r.target))?;
            Some((pkg.part(&name)?.data.clone(), name))
        });
        match (found, l.picture.as_mut()) {
            (Some((data, name)), Some(p)) => {
                doc.media
                    .entry(name.clone())
                    .or_insert_with(|| Arc::new(data));
                p.media = name;
            }
            _ => l.picture = None,
        }
    }
    Ok(())
}

/// ECMA-376 Part 1, §17.9 Numbering.
fn read_numbering(data: &[u8], part: &str) -> Result<Numbering> {
    let mut r = XmlReader::new(data, part);
    let mut n = Numbering::default();
    let mut links: Vec<NumStyleLink> = Vec::new();
    let mut pictures: HashMap<i64, Box<bo_model::PictureBullet>> = HashMap::new();
    loop {
        let at = r.pos();
        match r.read()? {
            Event::Start(e) => match name(&e) {
                // §17.9.1 abstractNum
                b"abstractNum" => {
                    let id = int(&e, b"abstractNumId").unwrap_or(0) as i32;
                    let mut levels = Vec::new();
                    children(&mut r, |r, e, s, _| {
                        if s && name(e) == b"lvl" {
                            levels.push(read_level(r, e, &pictures)?);
                            return Ok(true);
                        }
                        // §17.9.27 styleLink, §17.9.21 numStyleLink.
                        let link = name(e);
                        if matches!(link, b"styleLink" | b"numStyleLink") {
                            if let Some(style) = attr(e, b"val").filter(|v| !v.is_empty()) {
                                links.push(NumStyleLink {
                                    abstract_id: id,
                                    style,
                                    definition: link == b"styleLink",
                                });
                            }
                        }
                        Ok(!s)
                    })?;
                    n.abstracts.push(AbstractNum { id, levels });
                }
                // §17.9.15 num
                b"num" => {
                    let id = int(&e, b"numId").unwrap_or(0) as i32;
                    let mut abstract_id = 0;
                    let mut overrides = Vec::new();
                    children(&mut r, |r, e, s, _| {
                        match name(e) {
                            b"abstractNumId" => abstract_id = int(e, b"val").unwrap_or(0) as i32,
                            b"lvlOverride" if s => {
                                let ilvl = int(e, b"ilvl").unwrap_or(0) as u8;
                                children(r, |_, e, s, _| {
                                    if name(e) == b"startOverride" {
                                        overrides.push((ilvl, first_number(e)));
                                    }
                                    Ok(!s)
                                })?;
                                return Ok(true);
                            }
                            _ => {}
                        }
                        Ok(!s)
                    })?;
                    n.nums.push(Num {
                        id,
                        abstract_id,
                        start_overrides: overrides,
                    });
                }
                // §17.9.20 numPicBullet (before the abstract definitions).
                b"numPicBullet" => {
                    let id = int(&e, b"numPicBulletId").unwrap_or(0);
                    let raw = capture(&mut r, true, at)?;
                    if let Some((media, w, h)) = crate::ole::bullet_picture(&raw.xml, part) {
                        let picture = bo_model::PictureBullet {
                            media,
                            width: Emu(w),
                            height: Emu(h),
                        };
                        pictures.insert(id, Box::new(picture));
                    }
                }
                b"numbering" => {}
                _ => r.skip_element()?,
            },
            Event::Eof => break,
            _ => {}
        }
    }
    // §17.9.21 numStyleLink: such a definition has no levels of its own, they are those of
    // the numbering style.
    for l in links.iter().filter(|l| !l.definition) {
        let levels = links
            .iter()
            .find(|d| d.definition && d.style == l.style)
            .and_then(|d| n.abstracts.iter().find(|a| a.id == d.abstract_id))
            .map(|a| a.levels.clone());
        if let (Some(levels), Some(a)) = (
            levels,
            n.abstracts
                .iter_mut()
                .find(|a| a.id == l.abstract_id && a.levels.is_empty()),
        ) {
            a.levels = levels;
        }
    }
    n.style_links = links;
    Ok(n)
}

/// §17.9.6 lvl
fn read_level<'a>(
    r: &mut XmlReader<'a>,
    e: &BytesStart<'a>,
    pictures: &HashMap<i64, Box<bo_model::PictureBullet>>,
) -> Result<Level> {
    let mut l = Level {
        ilvl: int(e, b"ilvl").unwrap_or(0).clamp(0, 8) as u8,
        start: 1,
        format: NumFormat::Decimal,
        text: String::new(),
        align: Alignment::Left,
        ppr: ParaProps::default(),
        rpr: RunProps::default(),
        restart: None,
        suffix: "tab".into(),
        pstyle: None,
        is_lgl: false,
        picture: None,
    };
    children(r, |r, e, s, _| {
        match name(e) {
            b"start" => l.start = first_number(e),
            b"numFmt" => l.format = NumFormat::parse(&attr(e, b"val").unwrap_or_default()),
            // §17.9.9 lvlPicBulletId.
            b"lvlPicBulletId" => {
                l.picture = int(e, b"val").and_then(|id| pictures.get(&id)).cloned();
            }
            b"lvlText" => l.text = attr(e, b"val").unwrap_or_default(),
            b"lvlJc" => l.align = align(attr(e, b"val").as_deref()).unwrap_or_default(),
            // ECMA-376 Part 1, §17.9.10 lvlRestart.
            b"lvlRestart" => l.restart = int(e, b"val").map(|v| v.clamp(0, 9) as u8),
            // §17.9.4 isLgl (on/off).
            b"isLgl" => l.is_lgl = on_off(e),
            // §17.9.23 pStyle: paragraph style linked to the level.
            b"pStyle" => l.pstyle = attr(e, b"val").filter(|v| !v.is_empty()),
            b"suff" => l.suffix = attr(e, b"val").unwrap_or_else(|| "tab".into()),
            b"pPr" if s => {
                l.ppr = read_ppr(r, None)?;
                return Ok(true);
            }
            b"rPr" if s => {
                l.rpr = read_rpr(r)?;
                return Ok(true);
            }
            _ => {}
        }
        Ok(!s)
    })?;
    Ok(l)
}

/// §17.15.1 settings — defaultTabStop, evenAndOddHeaders.
fn read_settings(data: &[u8], part: &str, doc: &mut Document) -> Result<()> {
    let mut r = XmlReader::new(data, part);
    loop {
        match r.read()? {
            // §17.11.11 footnotePr / §17.11.4 endnotePr (document-wide, CT_FtnDocProps /
            // CT_EdnDocProps: the separator references they hold are not needed).
            Event::Start(e) if matches!(name(&e), b"footnotePr" | b"endnotePr") => {
                let np = read_note_pr(&mut r)?;
                if name(&e) == b"footnotePr" {
                    doc.footnote_pr = np;
                } else {
                    doc.endnote_pr = np;
                }
            }
            Event::Start(e) | Event::Empty(e) => match name(&e) {
                // §17.14.22 mainDocumentType (in §17.14.20 mailMerge)
                b"mainDocumentType" => {
                    doc.design.merge_kind =
                        attr(&e, b"val").and_then(|v| bo_model::MergeKind::from_xml(&v));
                }
                b"defaultTabStop" => doc.default_tab_stop = twips(&e, b"val"),
                b"evenAndOddHeaders" => doc.even_and_odd_headers = on_off(&e),
                // §17.15.1.57 mirrorMargins, §17.15.1.49 gutterAtTop, §17.15.1.13
                // bookFoldPrinting, §17.15.1.65 printTwoOnOne.
                b"mirrorMargins" => doc.pages.mirror_margins = on_off(&e),
                b"gutterAtTop" => doc.pages.gutter_at_top = on_off(&e),
                b"bookFoldPrinting" => doc.pages.book_fold = on_off(&e),
                b"printTwoOnOne" => doc.pages.two_on_one = on_off(&e),
                b"autoHyphenation" => doc.hyphenation.auto = on_off(&e), // §17.15.1.10
                // §17.15.1.52 hyphenationZone
                b"hyphenationZone" => doc.hyphenation.zone = twips(&e, b"val"),
                // §17.15.1.21 consecutiveHyphenLimit
                b"consecutiveHyphenLimit" => {
                    doc.hyphenation.consecutive_limit =
                        int(&e, b"val").map(|v| v.clamp(0, 32_767) as u16);
                }
                // §17.15.1.40 doNotHyphenateCaps
                b"doNotHyphenateCaps" => doc.hyphenation.no_caps = on_off(&e),
                // §17.15.1.32 displayBackgroundShape
                b"displayBackgroundShape" => doc.design.display_background_shape = on_off(&e),
                // §17.15.1.18 bordersDoNotSurroundHeader, §17.15.1.19 …Footer (CT_OnOff)
                b"bordersDoNotSurroundHeader" => {
                    doc.design.borders_do_not_surround_header = on_off(&e);
                }
                b"bordersDoNotSurroundFooter" => {
                    doc.design.borders_do_not_surround_footer = on_off(&e);
                }
                // §17.15.1.20 clrSchemeMapping
                b"clrSchemeMapping" => {
                    let attrs: Vec<(String, String)> = e
                        .attributes()
                        .flatten()
                        .map(|a| {
                            let key = a.key.local_name().into_inner().to_owned();
                            (key, a.value.to_string())
                        })
                        .collect();
                    doc.design.color_map = bo_model::theme_color::scheme_map(
                        attrs.iter().map(|(k, v)| (k.as_str(), v.as_str())),
                    );
                }
                // §17.15.1 doNotShadeFormData (CT_OnOff)
                b"doNotShadeFormData" => doc.design.do_not_shade_form_data = on_off(&e),
                // §22.1.2.62 mathPr, its children.
                n if e.name().prefix().is_some_and(|p| p.as_ref() == "m") => {
                    math_setting(&mut doc.design.math, n, &e);
                }
                // §17.15.1.29 documentProtection
                b"documentProtection" => {
                    doc.protection = Some(crate::forms::read_protection(&e));
                }
                // §17.15.1.89 trackRevisions (CT_OnOff)
                b"trackRevisions" => doc.track_revisions = on_off(&e),
                // §17.15.3 doNotExpandShiftReturn (in §17.15.1.21 compat)
                b"doNotExpandShiftReturn" => doc.do_not_expand_shift_return = on_off(&e),
                // [MS-DOCX] §2.3.1 compatSetting `compatibilityMode` (in §17.15.1.21 compat)
                b"compatSetting" if attr(&e, b"name").as_deref() == Some("compatibilityMode") => {
                    doc.compat_mode = int(&e, b"val").and_then(|v| u16::try_from(v).ok());
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

/// Ids of the special footnotes the settings name (§17.11.9 footnote, in the document-wide
/// §17.11.11 footnotePr).
fn named_footnotes(data: &[u8], part: &str) -> Result<Vec<i32>> {
    let mut r = XmlReader::new(data, part);
    let mut ids = Vec::new();
    loop {
        match r.read()? {
            Event::Start(e) | Event::Empty(e) if name(&e) == b"footnote" => {
                ids.extend(int(&e, b"id").and_then(|v| i32::try_from(v).ok()));
            }
            Event::Eof => return Ok(ids),
            _ => {}
        }
    }
}

/// The paragraph of a separator without space around it.
fn plain_separator() -> bo_model::Paragraph {
    let props = bo_model::ParaProps {
        space_before: Some(Twips(0)),
        space_after: Some(Twips(0)),
        line_spacing: Some(bo_model::LineSpacing::Auto(240)),
        ..bo_model::ParaProps::default()
    };
    bo_model::Paragraph::new(props, Vec::new())
}

/// Notes of a part by id, the continuation notice (§17.18.33) and the paragraph of the separator
/// (§17.11.23).
type NotesPart = (
    BTreeMap<i32, Vec<Block>>,
    Option<Vec<Block>>,
    Option<(i32, bo_model::Paragraph)>,
);

/// §17.11 footnotes / endnotes.
fn read_notes(
    data: &[u8],
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<NotesPart> {
    let mut r = XmlReader::new(data, &ctx.part);
    let mut out = BTreeMap::new();
    let mut notice = None;
    let mut separator = None;
    loop {
        match r.read()? {
            Event::Start(e) => match name(&e) {
                b"footnote" | b"endnote" => {
                    let id = int(&e, b"id").unwrap_or(0) as i32;
                    // §17.18.33 ST_FtnEdn: separator, continuationSeparator,
                    // continuationNotice or normal.
                    let kind = attr(&e, b"type");
                    let mut blocks = read_blocks(&mut r, ctx, media, &mut None)?;
                    crate::story_end::close(&mut blocks);
                    match kind.as_deref() {
                        None | Some("normal") => {
                            out.insert(id, blocks);
                        }
                        Some("continuationNotice") => notice = Some(blocks),
                        Some("separator") => {
                            let own = blocks.iter().find_map(Block::as_paragraph);
                            separator = own.map(|p| (id, p.clone()));
                        }
                        _ => {}
                    }
                }
                b"footnotes" | b"endnotes" => {}
                _ => r.skip_element()?,
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((out, notice, separator))
}

// ---------------------------------------------------------------- body

/// ECMA-376 Part 1, §17.2.2 body. Returns the text before / after the body children.
fn read_body(
    data: &[u8],
    ctx: &Ctx<'_>,
    doc: &mut Document,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<(String, String)> {
    let mut r = XmlReader::new(data, &ctx.part);
    loop {
        let at = r.pos();
        match r.read()? {
            // §17.2.1 background (before the body): the page colour.
            Event::Empty(e) if name(&e) == b"background" => {
                doc.design.background = color_attr(&e, b"color");
                doc.design.background_theme = theme_attr(&e, THEME_COLOR);
            }
            // A fill effect (gradient, texture, pattern, picture) is a VML `v:background`
            // inside (ECMA-376 Part 4, §19.1.2.2 background, §19.1.2.5 fill).
            Event::Start(e) if name(&e) == b"background" => {
                doc.design.background = color_attr(&e, b"color");
                doc.design.background_theme = theme_attr(&e, THEME_COLOR);
                let raw = capture(&mut r, true, at)?;
                let dom = bo_drawingml::dom::parse(raw.xml.as_bytes(), &ctx.part).ok();
                if let Some((fill, color)) = dom.as_ref().and_then(|d| {
                    crate::page_fill::read(d, doc.design.background, |id| ctx.target(id))
                }) {
                    if let Some(img) = &fill.image {
                        if !media.contains_key(img) {
                            if let Some(p) = ctx.pkg.part(img) {
                                media.insert(img.clone(), Arc::new(p.data.clone()));
                            }
                        }
                    }
                    doc.design.background = doc.design.background.or(color);
                    doc.design.background_fill = Some(fill);
                }
            }
            Event::Start(e) if name(&e) == b"body" => {
                let prefix = r.slice(0, r.pos());
                let mut sections: Vec<Section> = Vec::new();
                let mut blocks: Vec<Block> = Vec::new();
                let end = r.depth() - 1;
                let body_end;
                loop {
                    let before = r.pos();
                    match r.read()? {
                        Event::Start(e) => {
                            let n = name(&e);
                            if n == b"sectPr" {
                                let mut sec = read_sect_pr(&mut r, ctx, media, before)?;
                                crate::story_end::close(&mut blocks);
                                sec.blocks = std::mem::take(&mut blocks);
                                sections.push(sec);
                            } else {
                                let mut sect = None;
                                let b = read_block(&mut r, &e, ctx, media, before, &mut sect)?;
                                blocks.extend(b);
                                if let Some(mut sec) = sect {
                                    sec.blocks = std::mem::take(&mut blocks);
                                    sections.push(sec);
                                }
                            }
                        }
                        Event::Empty(e) => {
                            if name(&e) == b"sectPr" {
                                let mut sec = Section::default();
                                sec.src = Some(Raw::new(
                                    r.slice(before, r.pos()),
                                    sec.props_fingerprint(),
                                ));
                                crate::story_end::close(&mut blocks);
                                sec.blocks = std::mem::take(&mut blocks);
                                sections.push(sec);
                            } else if name(&e) == b"p" {
                                // §17.3.1.22 p written as `<w:p/>` (an empty paragraph, as
                                // python-docx and others write it) is a paragraph, not opaque.
                                let mut p = Paragraph::default();
                                p.src = Some(Raw::new(
                                    r.slice(before, r.pos()),
                                    p.content_fingerprint(),
                                ));
                                blocks.push(Block::Paragraph(p));
                            } else {
                                blocks.push(Block::Opaque(Raw::new(r.slice(before, r.pos()), 0)));
                            }
                        }
                        Event::End(_) if r.depth() == end => {
                            body_end = before;
                            break;
                        }
                        Event::Eof => return Err(r.err("unexpected end of body").into()),
                        _ => {}
                    }
                }
                if !blocks.is_empty() || sections.is_empty() {
                    // Body without a final sectPr: defaults (§17.6.17).
                    crate::story_end::close(&mut blocks);
                    sections.push(Section::new(blocks));
                }
                doc.sections = sections;
                let suffix = r.slice(body_end, data.len());
                return Ok((prefix, suffix));
            }
            Event::Eof => {
                doc.sections = vec![Section::default()];
                return Ok((String::new(), String::new()));
            }
            _ => {}
        }
    }
}

/// Read blocks until the end of the current element.
fn read_blocks(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    sect: &mut Option<Section>,
) -> Result<Vec<Block>> {
    let mut out = Vec::new();
    let end = r.depth() - 1;
    loop {
        let before = r.pos();
        match r.read()? {
            Event::Start(e) => {
                if name(&e) == b"tcPr" {
                    // handled by caller (table cells); never reached here
                    r.skip_element()?;
                } else {
                    let b = read_block(r, &e, ctx, media, before, sect)?;
                    out.extend(b);
                }
            }
            Event::Empty(e) => {
                let raw = Raw::new(r.slice(before, r.pos()), 0);
                if name(&e) == b"p" {
                    let mut p = Paragraph::default();
                    p.src = Some(Raw::new(raw.xml, p.content_fingerprint()));
                    out.push(Block::Paragraph(p));
                } else {
                    out.push(Block::Opaque(raw));
                }
            }
            Event::End(_) if r.depth() == end => return Ok(out),
            Event::Eof => return Err(r.err("unexpected end").into()),
            _ => {}
        }
    }
}

fn read_block<'a>(
    r: &mut XmlReader<'a>,
    e: &BytesStart<'a>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    before: usize,
    sect: &mut Option<Section>,
) -> Result<Vec<Block>> {
    if name(e) == b"sdt" {
        return read_sdt_block(r, ctx, media, before, sect);
    }
    Ok(vec![match name(e) {
        b"p" => {
            let mut p = read_paragraph(r, ctx, media, sect)?;
            p.src = Some(Raw::new(r.slice(before, r.pos()), p.content_fingerprint()));
            Block::Paragraph(p)
        }
        b"tbl" => {
            let mut t = read_table(r, ctx, media)?;
            t.src = Some(Raw::new(r.slice(before, r.pos()), t.content_fingerprint()));
            Block::Table(t)
        }
        _ => Block::Opaque(capture(r, true, before)?),
    }])
}

/// §17.5.2.29 sdt around block content: its paragraphs with markers at the start of the first and
/// the end of the last; a control around tables or nothing stays as read.
fn read_sdt_block(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    before: usize,
    sect: &mut Option<Section>,
) -> Result<Vec<Block>> {
    if r.depth() > MAX_WRAPPER_DEPTH {
        return Err(r.err("content controls nested too deeply").into());
    }
    let mut cc = None;
    let mut inner: Option<Vec<Block>> = None;
    children(r, |r, e, s, at| match name(e) {
        b"sdtPr" => {
            let raw = capture(r, s, at)?;
            cc = Some(parse_sdt_pr(&raw.xml, true));
            Ok(true)
        }
        b"sdtContent" if s => {
            inner = Some(read_blocks(r, ctx, media, sect)?);
            Ok(true)
        }
        _ => Ok(!s),
    })?;
    let raw = Raw::new(r.slice(before, r.pos()), 0);
    match (cc, inner) {
        (Some(cc), Some(mut blocks))
            if !blocks.is_empty() && blocks.iter().all(|b| matches!(b, Block::Paragraph(_))) =>
        {
            let n = blocks.len();
            for (k, b) in blocks.iter_mut().enumerate() {
                let Block::Paragraph(p) = b else { continue };
                if k == 0 {
                    p.runs.insert(
                        0,
                        Run {
                            props: RunProps::default(),
                            content: vec![RunContent::ControlStart(Box::new(cc.clone()))],
                        },
                    );
                }
                if k + 1 == n {
                    p.runs.push(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::ControlEnd(true)],
                    });
                }
                // The paragraph's own XML still stands for it (the markers are written around).
                let fp = p.content_fingerprint();
                if let Some(src) = p.src.take() {
                    p.src = Some(Raw::new(src.xml, fp));
                }
            }
            Ok(blocks)
        }
        _ => Ok(vec![Block::Opaque(raw)]),
    }
}

/// §17.5.2.38 sdtPr: id, alias, tag, lock, placeholder and the kind of control.
pub(crate) fn parse_sdt_pr(xml: &str, block: bool) -> ContentControl {
    let mut cc = ContentControl {
        id: None,
        alias: None,
        tag: None,
        kind: ControlKind::RichText,
        lock: None,
        placeholder: false,
        block,
        props_xml: Some(xml.to_owned()),
        data_binding: None,
        appearance: None,
        color: None,
        temporary: false,
    };
    let wrapped =
        format!("<x xmlns:w=\"{W_NS}\" xmlns:w14=\"{W14_NS}\" xmlns:w15=\"{W15_NS}\">{xml}</x>");
    let Ok(root) = bo_drawingml::dom::parse(wrapped.as_bytes(), "/sdtPr") else {
        return cc;
    };
    let Some(pr) = root.elements().next() else {
        return cc;
    };
    let val = |e: &bo_model::slide::XmlElement| {
        e.attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some("val"))
            .map(|(_, v)| v.clone())
    };
    let attr_of = |e: &bo_model::slide::XmlElement, local: &str| {
        e.attrs
            .iter()
            .find(|(k, _)| k.rsplit(':').next() == Some(local))
            .map(|(_, v)| v.clone())
    };
    let on = |v: Option<String>| !matches!(v.as_deref(), Some("0" | "false" | "off"));
    let items = |e: &bo_model::slide::XmlElement| -> Vec<(String, String)> {
        e.elements()
            .filter(|li| li.local() == "listItem")
            .map(|li| {
                let v = attr_of(li, "value").unwrap_or_default();
                (attr_of(li, "displayText").unwrap_or_else(|| v.clone()), v)
            })
            .collect()
    };
    let symbol = |e: Option<&bo_model::slide::XmlElement>, default: char| {
        e.and_then(|s| attr_of(s, "val"))
            .and_then(|h| u32::from_str_radix(&h, 16).ok())
            .and_then(char::from_u32)
            .unwrap_or(default)
    };
    let repeating = pr.elements().any(|c| c.local() == "repeatingSection");
    for c in pr.elements() {
        match c.local() {
            "id" => cc.id = val(c).and_then(|v| v.trim().parse().ok()),
            "alias" => cc.alias = val(c),
            "tag" => cc.tag = val(c),
            "lock" => cc.lock = val(c),
            "showingPlcHdr" => cc.placeholder = on(val(c)),
            "text" => {
                cc.kind = ControlKind::Text {
                    multi_line: attr_of(c, "multiLine").is_some_and(|v| v == "1" || v == "true"),
                };
            }
            "richText" => cc.kind = ControlKind::RichText,
            "picture" => cc.kind = ControlKind::Picture,
            "comboBox" => cc.kind = ControlKind::ComboBox(items(c)),
            "dropDownList" => cc.kind = ControlKind::DropDown(items(c)),
            "date" => {
                cc.kind = ControlKind::Date {
                    format: c
                        .elements()
                        .find(|x| x.local() == "dateFormat")
                        .and_then(val)
                        .unwrap_or_else(|| "dd/MM/yyyy".into()),
                    full_date: attr_of(c, "fullDate"),
                    // §17.5.2.40 storeMappedDataAs.
                    store_as: c
                        .elements()
                        .find(|x| x.local() == "storeMappedDataAs")
                        .and_then(val),
                    // §17.5.2 lid: the language of the date shown.
                    lid: c.elements().find(|x| x.local() == "lid").and_then(val),
                };
            }
            "checkbox" => {
                let el = |n: &str| c.elements().find(|x| x.local() == n);
                cc.kind = ControlKind::Checkbox {
                    checked: el("checked").is_some_and(|x| on(val(x))),
                    on: symbol(el("checkedState"), '\u{2612}'),
                    off: symbol(el("uncheckedState"), '\u{2610}'),
                };
            }
            // §17.5.2.6 dataBinding (w:xpath, w:prefixMappings, w:storeItemID); the w15
            // variant ([MS-DOCX] w15:dataBinding: the node-set of a repeating section) is kept
            // in the XML only for other controls.
            "dataBinding" if c.name.starts_with("w:") || repeating => {
                cc.data_binding = attr_of(c, "xpath").map(|xpath| DataBinding {
                    xpath,
                    prefix_mappings: attr_of(c, "prefixMappings").unwrap_or_default(),
                    store_item_id: attr_of(c, "storeItemID"),
                });
            }
            "repeatingSection" => cc.kind = ControlKind::RepeatingSection,
            "repeatingSectionItem" => cc.kind = ControlKind::RepeatingSectionItem,
            "group" => cc.kind = ControlKind::Group,
            // §17.5.2 docPartList: a building block gallery (docPartGallery, docPartCategory).
            "docPartList" => {
                let child = |n: &str| c.elements().find(|x| x.local() == n).and_then(val);
                cc.kind = ControlKind::Gallery {
                    gallery: child("docPartGallery").unwrap_or_default(),
                    category: child("docPartCategory"),
                };
            }
            "citation" | "bibliography" | "equation" | "docPartObj" => {
                cc.kind = ControlKind::Other;
            }
            // §17.5.2 temporary: removed once the contents are edited.
            "temporary" => cc.temporary = on(val(c)),
            // [MS-DOCX] w15:appearance and w15:color.
            "appearance" if c.name.starts_with("w15:") => cc.appearance = val(c),
            "color" if c.name.starts_with("w15:") => cc.color = val(c),
            _ => {}
        }
    }
    cc
}

/// ECMA-376 Part 1, §17.3.1.22 p.
fn read_paragraph(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    sect: &mut Option<Section>,
) -> Result<Paragraph> {
    let mut p = Paragraph::default();
    read_para_children(r, ctx, media, sect, &mut p, &RunCtx::default())?;
    crate::forms::collapse_form_fields(&mut p.runs);
    link_items(&mut p.runs);
    collapse_simple_fields(&mut p.runs);
    Ok(p)
}

/// Properties inherited by runs from their paragraph-level wrappers.
#[derive(Clone, Default)]
struct RunCtx {
    link: Option<String>,
    link_extra: Option<Box<bo_model::LinkExtra>>,
    ins: Option<RevMark>,
    del: Option<RevMark>,
}

impl RunCtx {
    fn apply(&self, props: &mut RunProps) {
        if let Some(l) = &self.link {
            props.link = Some(l.clone());
            props.link_extra.clone_from(&self.link_extra);
        }
        if self.ins.is_some() {
            props.ins.clone_from(&self.ins);
        }
        if self.del.is_some() {
            props.del.clone_from(&self.del);
        }
    }
}

/// Attributes of a tracked change (ECMA-376 Part 1, §17.13.5 `CT_TrackChange`).
fn rev_info(e: &BytesStart<'_>) -> RevisionInfo {
    RevisionInfo {
        id: int(e, b"id").unwrap_or(0) as i32,
        author: attr(e, b"author").unwrap_or_default(),
        date: attr(e, b"date"),
    }
}

fn read_para_children(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    sect: &mut Option<Section>,
    p: &mut Paragraph,
    rc: &RunCtx,
) -> Result<()> {
    children(r, |r, e, s, before| {
        match name(e) {
            b"pPr" if s => {
                p.props = read_ppr(r, Some((ctx, &mut *media, &mut *sect)))?;
            }
            b"r" if s => {
                let mut run = read_run(r, ctx, media)?;
                rc.apply(&mut run.props);
                p.runs.push(run);
            }
            // §17.16.22 hyperlink
            b"hyperlink" if s => {
                let target = attr(e, b"id")
                    .and_then(|id| ctx.external(&id).or_else(|| ctx.target(&id)))
                    .or_else(|| attr(e, b"anchor").map(|a| format!("#{a}")));
                let extra = bo_model::LinkExtra::new(attr(e, b"tooltip"), attr(e, b"tgtFrame"));
                let inner = RunCtx {
                    link_extra: extra.or_else(|| rc.link_extra.clone()),
                    link: target.or_else(|| rc.link.clone()),
                    ..rc.clone()
                };
                read_para_children(r, ctx, media, sect, p, &inner)?;
            }
            // §17.16.19 fldSimple
            b"fldSimple" => {
                let instr = attr(e, b"instr").unwrap_or_default();
                // §17.16.18 fldLock.
                let locked =
                    attr(e, b"fldLock").is_some_and(|v| v == "1" || v == "true" || v == "on");
                let mut inner = Paragraph::default();
                if s {
                    read_para_children(r, ctx, media, sect, &mut inner, rc)?;
                }
                let mut props = inner
                    .runs
                    .first()
                    .map(|x| x.props.clone())
                    .unwrap_or_default();
                rc.apply(&mut props);
                p.runs.push(Run {
                    props,
                    content: vec![RunContent::Field {
                        instr: instr.trim().to_owned(),
                        cached: inner.plain_text(),
                        locked,
                        codes: false,
                    }],
                });
            }
            // §17.13.5.18 ins / §17.13.5.25 moveTo: inserted content; §17.13.5.14 del /
            // §17.13.5.22 moveFrom: deleted content. Both are modelled on the runs.
            n @ (b"ins" | b"moveTo" | b"del" | b"moveFrom") if s => {
                let mark = RevMark {
                    info: rev_info(e),
                    moved: matches!(n, b"moveTo" | b"moveFrom"),
                };
                let mut inner = rc.clone();
                if matches!(n, b"ins" | b"moveTo") {
                    inner.ins = Some(mark);
                } else {
                    inner.del = Some(mark);
                }
                read_para_children(r, ctx, media, sect, p, &inner)?;
            }
            // §17.13.4.4 commentRangeStart / §17.13.4.3 commentRangeEnd
            n @ (b"commentRangeStart" | b"commentRangeEnd") => {
                if s {
                    r.skip_element()?;
                }
                let id = int(e, b"id").unwrap_or(0) as i32;
                p.runs.push(Run {
                    props: RunProps {
                        link: rc.link.clone(),
                        link_extra: rc.link_extra.clone(),
                        ..RunProps::default()
                    },
                    content: vec![if n == b"commentRangeStart" {
                        RunContent::CommentStart(id)
                    } else {
                        RunContent::CommentEnd(id)
                    }],
                });
            }
            // smartTag/customXml/sdt wrappers descend.
            b"smartTag" | b"customXml" | b"sdt" if s && r.depth() > MAX_WRAPPER_DEPTH => {
                return Err(r.err("content controls nested too deeply").into());
            }
            b"smartTag" | b"customXml" if s => {
                read_para_children(r, ctx, media, sect, p, rc)?;
            }
            // §17.5.2.31 sdt (run-level content control): its content between markers.
            b"sdt" if s => {
                let mut started = false;
                children(r, |r, e, s, at| match name(e) {
                    b"sdtPr" => {
                        let raw = capture(r, s, at)?;
                        p.runs.push(Run {
                            props: RunProps::default(),
                            content: vec![RunContent::ControlStart(Box::new(parse_sdt_pr(
                                &raw.xml, false,
                            )))],
                        });
                        started = true;
                        Ok(true)
                    }
                    b"sdtContent" if s => {
                        read_para_children(r, ctx, media, sect, p, rc)?;
                        Ok(true)
                    }
                    _ => Ok(!s),
                })?;
                if started {
                    p.runs.push(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::ControlEnd(false)],
                    });
                }
            }
            // Other paragraph-level markup is kept verbatim.
            _ => {
                let raw = capture(r, s, before)?;
                // An Office Math zone inside §17.13.5.18 ins / §17.13.5.14 del (CT_RunTrackChange
                // allows m:oMath / m:oMathPara) is an inserted / deleted equation.
                let props = if bo_model::index::is_math_xml(&raw.xml) {
                    RunProps {
                        ins: rc.ins.clone(),
                        del: rc.del.clone(),
                        ..RunProps::default()
                    }
                } else {
                    RunProps::default()
                };
                p.runs.push(Run {
                    props,
                    content: vec![RunContent::Markup(raw)],
                });
            }
        }
        Ok(true)
    })
}

/// Collapse `begin … instr … separate … result … end` sequences of PAGE / NUMPAGES /
/// SECTIONPAGES / DATE / TIME fields that are complete inside one paragraph into a
/// single [`RunContent::Field`], so layout can compute the value.
fn collapse_simple_fields(runs: &mut Vec<Run>) {
    let is_fld = |c: &RunContent, kind: &str| match c {
        RunContent::Opaque(raw) => {
            raw.xml.contains("fldChar") && raw.xml.contains(&format!("\"{kind}\""))
        }
        _ => false,
    };
    let mut i = 0;
    while i < runs.len() {
        if !runs[i].content.iter().any(|c| is_fld(c, "begin")) {
            i += 1;
            continue;
        }
        // Find matching end (no nesting supported for collapse).
        let mut instr = String::new();
        let mut cached = String::new();
        let mut in_result = false;
        let mut end = None;
        let mut nested = false;
        // Only field structure and result text inside the range (nothing would be lost).
        let mut clean = true;
        for (j, run) in runs.iter().enumerate().skip(i) {
            for c in &run.content {
                match c {
                    c if is_fld(c, "begin") && j != i => nested = true,
                    c if is_fld(c, "begin") => {}
                    c if is_fld(c, "separate") => in_result = true,
                    c if is_fld(c, "end") => end = Some(j),
                    RunContent::Opaque(raw) if raw.xml.contains("instrText") => {
                        instr.push_str(&instr_text(&raw.xml));
                    }
                    RunContent::Text(t) if in_result => cached.push_str(t),
                    _ => clean = false,
                }
                if end.is_some() {
                    break;
                }
            }
            if end.is_some() {
                break;
            }
        }
        let kind = instr
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        // Page fields are computed by layout; SEQ (§17.16.5.56), REF (§17.16.5.51),
        // PAGEREF (§17.16.5.45) and MERGEFIELD (§17.16.5.35) by "update fields" and
        // mail merge, CITATION (§17.16.5.8) from the document's sources — those only
        // when the range holds nothing else.
        let simple = matches!(
            kind.as_str(),
            "PAGE" | "NUMPAGES" | "SECTIONPAGES" | "DATE" | "TIME"
        ) || (clean
            && matches!(
                kind.as_str(),
                "SEQ" | "REF" | "PAGEREF" | "MERGEFIELD" | "CITATION"
            ));
        // An enclosed character (§17.16.5.17 EQ `\o\ac`) whose parts have their own sizes: the
        // field takes the size of its begin character, and text smaller than that is what the
        // raised form of the code says.
        if clean && !nested && kind == "EQ" {
            // Nothing may follow the end character in its run: it would be lost.
            let whole = end.filter(|&j| runs[j].content.last().is_some_and(|c| is_fld(c, "end")));
            if let (Some(e), Some(j)) = (bo_model::enclose::Enclosed::parse(&instr), whole) {
                let field = enclosed_field(&runs[i..=j], e, &instr);
                runs.splice(i..=j, [field]);
                i += 1;
                continue;
            }
            // Any other equation of the field (fraction, radical…): drawn as from `fldSimple`.
            if let Some(j) = whole.filter(|_| bo_model::eq::to_omml(&instr).is_some()) {
                let props = runs[i].props.clone();
                let field = RunContent::Field {
                    instr: instr.trim().to_owned(),
                    cached,
                    locked: false,
                    codes: false,
                };
                runs.splice(
                    i..=j,
                    [Run {
                        props,
                        content: vec![field],
                    }],
                );
                i += 1;
                continue;
            }
        }
        match end {
            Some(j) if simple && !nested => {
                let props = runs[i].props.clone();
                runs.splice(
                    i..=j,
                    [Run {
                        props,
                        content: vec![RunContent::Field {
                            instr: instr.trim().to_owned(),
                            cached,
                            locked: false,
                            codes: false,
                        }],
                    }],
                );
                i += 1;
            }
            _ => i += 1,
        }
    }
}

/// The runs of a field enclosing a character as one run.
fn enclosed_field(runs: &[Run], mut e: bo_model::enclose::Enclosed, instr: &str) -> Run {
    let mut props = runs[0].props.clone();
    // After the opening bracket only: the letters of `eq \o\ac` stand before it.
    let mut open = false;
    let text_size = runs
        .iter()
        .find(|r| {
            r.content.iter().any(|c| match c {
                RunContent::Opaque(raw) if raw.xml.contains("instrText") => {
                    let code = instr_text(&raw.xml);
                    let inner = if open {
                        Some(code.as_str())
                    } else {
                        code.split_once('(').map(|(_, rest)| rest)
                    };
                    open |= inner.is_some();
                    inner.is_some_and(|t| t.contains(&e.text))
                }
                _ => false,
            })
        })
        .and_then(|r| r.props.size);
    let instr = match (props.size, text_size) {
        (Some(around), Some(text)) if e.enlarge && text < around => {
            e.enlarge = false;
            e.instr(around.0)
        }
        // Only the text says its size: the size the frame is laid out from.
        (None, Some(text)) if e.enlarge => {
            props.size = Some(text);
            instr.trim().to_owned()
        }
        _ => instr.trim().to_owned(),
    };
    Run {
        props,
        content: vec![RunContent::Field {
            instr,
            cached: e.text,
            locked: false,
            codes: false,
        }],
    }
}

/// Extract the text of a `w:instrText` element.
fn instr_text(xml: &str) -> String {
    let Some(gt) = xml.find('>') else {
        return String::new();
    };
    let rest = &xml[gt + 1..];
    let end = rest.rfind("</").unwrap_or(rest.len());
    unescape(&rest[..end])
}

/// ECMA-376 Part 1, §17.3.2.25 r.
fn read_run(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Run> {
    let mut run = Run::default();
    children(r, |r, e, s, before| {
        match name(e) {
            b"rPr" if s => run.props = read_rpr(r)?,
            // §17.3.3.31 t, §17.3.3.7 delText (text of a deleted run)
            b"t" | b"delText" => {
                if s {
                    let t = read_text(r)?;
                    if !t.is_empty() {
                        run.content.push(RunContent::Text(t));
                    }
                }
            }
            b"tab" => run.content.push(RunContent::Tab), // §17.3.3.32
            // §17.3.3.1 br
            b"br" => run.content.push(match attr(e, b"type").as_deref() {
                Some("page") => RunContent::PageBreak,
                Some("column") => RunContent::ColumnBreak,
                _ => RunContent::LineBreak,
            }),
            b"cr" => run.content.push(RunContent::LineBreak), // §17.3.3.4
            b"noBreakHyphen" => run.content.push(RunContent::NoBreakHyphen),
            b"softHyphen" => run.content.push(RunContent::SoftHyphen),
            // §17.11.14 / §17.11.7
            b"footnoteReference" => run
                .content
                .push(RunContent::FootnoteRef(int(e, b"id").unwrap_or(0) as i32)),
            b"endnoteReference" => run
                .content
                .push(RunContent::EndnoteRef(int(e, b"id").unwrap_or(0) as i32)),
            b"footnoteRef" | b"endnoteRef" => run.content.push(RunContent::NoteMark),
            // §17.13.4.5 commentReference
            b"commentReference" => {
                if s {
                    r.skip_element()?;
                }
                run.content
                    .push(RunContent::CommentRef(int(e, b"id").unwrap_or(0) as i32));
            }
            // Rendered-page-break hints are caches; drop.
            b"lastRenderedPageBreak" => {}
            // §17.3.3.9 drawing
            b"drawing" if s => {
                let img = read_drawing(r, ctx, media)?;
                let raw = Raw::new(r.slice(before, r.pos()), 0);
                // Round 20: a shape with a picture fill (wps:wsp with a blipFill) is a shape.
                let shape_first = raw
                    .xml
                    .contains(":wsp")
                    .then(|| drawing_shape(&raw.xml, ctx, media))
                    .flatten();
                match drawing_ink(&raw.xml, ctx, media)
                    .or_else(|| drawing_group(&raw.xml, ctx, media))
                    .or(shape_first)
                    .or(img)
                    .or_else(|| drawing_shape(&raw.xml, ctx, media))
                {
                    Some(img) => run
                        .content
                        .push(RunContent::Image(Box::new(with_src(img, raw)))),
                    None => run.content.push(RunContent::Opaque(raw)),
                }
            }
            // ECMA-376 Part 3, §10.2.1 AlternateContent: picture fallback, a shape
            // (DrawingML choice or VML fallback), else verbatim.
            b"AlternateContent" if s => {
                let raw = capture(r, true, before)?;
                match drawing_ink(&raw.xml, ctx, media)
                    .or_else(|| drawing_group(&raw.xml, ctx, media))
                    .or_else(|| alternate_content_picture(&raw.xml, ctx, media))
                    .or_else(|| drawing_shape(&raw.xml, ctx, media))
                {
                    Some(img) => run
                        .content
                        .push(RunContent::Image(Box::new(with_src(img, raw)))),
                    None => run.content.push(RunContent::Opaque(raw)),
                }
            }
            // ECMA-376 Part 4, §19.1 VML picture container (legacy shapes / text boxes).
            b"pict" if s => {
                let raw = capture(r, true, before)?;
                match drawing_shape(&raw.xml, ctx, media) {
                    Some(img) => run
                        .content
                        .push(RunContent::Image(Box::new(with_src(img, raw)))),
                    None => run.content.push(RunContent::Opaque(raw)),
                }
            }
            // §17.3.3.19 object: an embedded or linked object shown through its preview
            // picture (CORE-EMBED-001); kept verbatim when it has none.
            b"object" if s => {
                let raw = capture(r, true, before)?;
                match ole_object(&raw.xml, ctx, media) {
                    Some(mut img) => {
                        img.src = Some(Raw::new(
                            raw.xml.clone(),
                            crate::ole::object_fingerprint(&img),
                        ));
                        run.content.push(RunContent::Image(Box::new(img)));
                    }
                    None => run.content.push(RunContent::Opaque(raw)),
                }
            }
            // §17.16.18 fldChar
            _ => {
                let raw = capture(r, s, before)?;
                run.content.push(RunContent::Opaque(raw));
            }
        }
        Ok(true)
    })?;
    Ok(run)
}

fn read_text(r: &mut XmlReader<'_>) -> Result<String> {
    let end = r.depth() - 1;
    let mut s = String::new();
    loop {
        match r.read()? {
            Event::Text(t) => s.push_str(&unescape(t.as_ref())),
            Event::GeneralRef(g) => {
                s.push_str(&unescape(&format!("&{};", <_ as AsRef<str>>::as_ref(&g))));
            }
            Event::CData(t) => s.push_str(t.as_ref()),
            Event::End(_) if r.depth() == end => return Ok(s),
            Event::Eof => return Err(r.err("unexpected EOF in w:t").into()),
            _ => {}
        }
    }
}

/// Part name of the drawing fallback of a SmartArt whose data model is relationship `dm`.
fn diagram_drawing_part(ctx: &Ctx<'_>, dm: &str) -> Option<String> {
    let data = ctx.pkg.part(&ctx.target(dm)?)?;
    let mut r = XmlReader::new(&data.data, &data.name);
    loop {
        match r.read().ok()? {
            Event::Start(e) | Event::Empty(e) if name(&e) == b"dataModelExt" => {
                return attr(&e, b"relId").and_then(|id| ctx.target(&id));
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// A `w:object` (§17.3.3.19) as a picture carrying its object (CORE-EMBED-001).
fn ole_object(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Image> {
    let rel = |id: &str| {
        let r = ctx.rels.get(id)?;
        Some(if r.mode == TargetMode::External {
            (r.target.clone(), true)
        } else {
            (bo_opc::resolve_target(&ctx.part, &r.target), false)
        })
    };
    let o = crate::ole::read(xml, &ctx.part, &rel)?;
    let media_name = ctx.target(&o.preview_rid)?;
    if !media.contains_key(&media_name) {
        let data = ctx.pkg.part(&media_name)?.data.clone();
        media.insert(media_name.clone(), Arc::new(data));
    }
    Some(Image {
        label: None,
        media: media_name,
        width: o.width,
        height: o.height,
        anchor: o.anchor,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        ole: Some(Box::new(o.ole)),
        src: None,
    })
}

/// Item of linked objects (§17.16.5.32 LINK field around the object): the field
/// instruction before a linked object names its source item.
fn link_items(runs: &mut [Run]) {
    let mut instr = String::new();
    for run in runs.iter_mut() {
        for c in &mut run.content {
            match c {
                RunContent::Opaque(raw)
                    if raw.xml.contains("fldChar") && raw.xml.contains("\"begin\"") =>
                {
                    instr.clear();
                }
                RunContent::Opaque(raw) if raw.xml.contains("instrText") => {
                    instr.push_str(&instr_text(&raw.xml));
                }
                RunContent::Image(img) => {
                    let Some(l) = img.ole.as_mut().and_then(|o| o.link.as_mut()) else {
                        continue;
                    };
                    if let Some((_, file, item)) = bo_model::ole::parse_link_instr(&instr) {
                        l.item = item;
                        if l.source.is_empty() {
                            l.source = file;
                        }
                        // The fingerprint follows the modelled object.
                        let fp = crate::ole::object_fingerprint(img);
                        if let Some(src) = img.src.as_mut() {
                            src.fingerprint = fp;
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// `mc:AlternateContent` in a run (ECMA-376 Part 3, §10.2.1): when its `mc:Fallback`
/// holds a picture (e.g. the image fallback of a SmartArt or shape), show that.
fn alternate_content_picture(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Image> {
    // A chartex frame ([MS-ODRAWXML] 2.24) in a choice: the chart itself.
    if xml.contains(bo_model::chart_part::NS_CX) {
        let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
        let mut in_choice = false;
        loop {
            match r.read().ok()? {
                Event::Start(e) if name(&e) == b"Choice" => in_choice = true,
                Event::End(e) if e.local_name().as_ref().as_bytes() == b"Choice" => {
                    in_choice = false;
                }
                Event::Start(e) if in_choice && name(&e) == b"drawing" => {
                    if let Some(img) = read_drawing(&mut r, ctx, media)
                        .ok()
                        .flatten()
                        .filter(|i| bo_model::chart_part::is_chart_name(&i.media))
                    {
                        return Some(img);
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
    }
    let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
    let mut in_fallback = false;
    loop {
        match r.read().ok()? {
            Event::Start(e) if name(&e) == b"Fallback" => in_fallback = true,
            Event::Start(e) if in_fallback && name(&e) == b"drawing" => {
                return read_drawing(&mut r, ctx, media).ok().flatten();
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// Attach the source XML of a drawing object; shapes record their fingerprint so an
/// unchanged shape is written back verbatim.
fn with_src(mut img: Image, raw: Raw) -> Image {
    // A moved floating picture is written again (§20.4.2.3 anchor): the
    // fingerprint of the position as read.
    let fp = if img.shape.is_some() {
        img.format = None;
        crate::shape::shape_fingerprint(&img)
    } else if bo_model::ink::is_ink_name(&img.media) {
        crate::ink::ink_fingerprint(&img)
    } else {
        // Adjustments and crop shape of the picture (CORE-PIC-001).
        let read_format = img.format.take();
        let svg = read_format.as_ref().and_then(|f| f.svg.clone());
        let kept = read_format
            .as_ref()
            .and_then(|f| f.artistic.as_ref())
            .and_then(|a| a.original.clone());
        let original = read_format.and_then(|f| f.removal).map(|r| r.original);
        let layer_original = original.clone();
        if let Some(mut p) = crate::picture::read(&raw.xml) {
            // Round 19: with an artistic effect (and no background removal) the blip is the
            // rendered copy and a14:imgLayer holds the original: the picture is the original.
            if p.format.removal.is_none() {
                match (p.format.artistic.as_mut(), layer_original) {
                    (Some(a), Some(o)) => a.rendered = Some(std::mem::replace(&mut img.media, o)),
                    // Layout round 11: an original BlueOffice cannot draw (the reference
                    // keeps it as an HD Photo `.wdp` part): the blip is still the rendered
                    // copy, shown as it is instead of applying the effect to it again.
                    (Some(a), None) if !img.media.is_empty() => {
                        a.rendered = Some(img.media.clone());
                        a.original = kept;
                    }
                    // Round 27: [MS-ODRAWXML] picture effects (sharpen / soften, saturation,
                    // colour temperature) also leave the rendered copy in the blip and the
                    // original in a14:imgLayer: the effects apply to the original, once.
                    (None, Some(o))
                        if p.format.fx.sharpen != 0
                            || p.format.fx.saturation.is_some()
                            || p.format.fx.temperature.is_some() =>
                    {
                        img.media = o;
                    }
                    // The original is an HD Photo (.wdp) BlueOffice cannot decode: the blip
                    // already shows the effects, so they are not applied to it again.
                    (None, None)
                        if raw.xml.split("imgLayer").nth(1).is_some_and(|rest| {
                            rest.split('>')
                                .next()
                                .is_some_and(|tag| tag.contains("embed="))
                        }) && (p.format.fx.sharpen != 0
                            || p.format.fx.saturation.is_some()
                            || p.format.fx.temperature.is_some()) =>
                    {
                        p.format.fx.sharpen = 0;
                        p.format.fx.saturation = None;
                        p.format.fx.temperature = None;
                    }
                    _ => {}
                }
            }
            // The original picture of a removed background, resolved while reading.
            p.format.removal = p.format.removal.zip(original).map(|(mut r, original)| {
                r.original = original;
                r
            });
            // The SVG version, resolved while reading (a part the package lacks is dropped).
            p.format.svg = p.format.svg.and(svg);
            img.format = (!p.format.is_plain()).then(|| Box::new(p.format));
        }
        crate::frame::fingerprint(&img)
    };
    img.src = Some(Raw::new(raw.xml, fp));
    img
}

/// Theme part of the main document (`word/theme/theme1.xml`, ECMA-376 Part 1 §14.2.7);
/// its font scheme goes to [`Document::theme_fonts`].
fn read_theme(pkg: &Package, main: &str, doc: &mut Document) -> Option<Arc<Theme>> {
    let name = pkg.related_part(main, REL_THEME).ok()??;
    let part = pkg.part(&name)?;
    let t = bo_drawingml::theme::parse_theme(&part.data, &part.name).ok()?;
    doc.design.theme_colors = bo_drawingml::theme::scheme_rgb(&t);
    let f = &t.fonts;
    doc.theme_fonts = ThemeFonts {
        major_latin: f.major.latin.typeface.clone(),
        major_east_asia: f.major.ea.typeface.clone(),
        major_cs: f.major.cs.typeface.clone(),
        minor_latin: f.minor.latin.typeface.clone(),
        minor_east_asia: f.minor.ea.typeface.clone(),
        minor_cs: f.minor.cs.typeface.clone(),
    };
    doc.design.shape_defaults = crate::shape_defaults::read(&t);
    Some(Arc::new(t))
}

/// Text box content (§17.17.1 txbxContent) of the first text box in `xml`.
fn txbx_blocks(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Vec<Block>> {
    let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
    loop {
        match r.read().ok()? {
            Event::Start(e) if name(&e) == b"txbxContent" => {
                let mut blocks = read_blocks(&mut r, ctx, media, &mut None).ok()?;
                crate::story_end::close(&mut blocks);
                return Some(blocks);
            }
            Event::Empty(e) if name(&e) == b"txbxContent" => return Some(Vec::new()),
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// A group of preset shapes with text (`wpg:wgp`, [MS-ODRAWXML] wordprocessingGroup) in the XML of
/// a `w:drawing` or `mc:AlternateContent`: its shapes become the media of a shape group
/// (`bo_model::diagram::group_name`, see the `group` module), drawn as they are; a
/// canvas (`wpc:wpc`, [MS-ODRAWXML] wordprocessingCanvas) becomes one too, see the `canvas` module.
/// Others keep the handling they had.
fn drawing_group(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Image> {
    use crate::shape::find_local;
    if !xml.contains(":wgp") && !xml.contains(":wpc") {
        return None;
    }
    let mut dom = bo_drawingml::dom::parse(xml.as_bytes(), &ctx.part).ok()?;
    ctx.text.apply(&mut dom);
    let canvas = find_local(&dom, "wpc");
    let mut pictures: Vec<String> = Vec::new();
    let mut inks: Vec<(String, Arc<Vec<u8>>)> = Vec::new();
    let tree = {
        let mut blip = |rid: &str| {
            let name = ctx.target(rid)?;
            let data = &ctx.pkg.part(&name)?.data;
            if canvas.is_some() && crate::ink::is_ink(data) {
                let key = ink_key(&name, data, ctx, media, &inks);
                inks.push((key.clone(), Arc::new(data.clone())));
                return Some(key);
            }
            pictures.push(name.clone());
            Some(name)
        };
        if let Some(wpc) = canvas {
            // §20.4.2.7 extent: the space of what is on the canvas.
            let e = find_local(&dom, "extent")?;
            let side = |a: &str| e.attr(a)?.parse::<i64>().ok().filter(|v| *v > 0);
            crate::group::drawing_from_wpc(wpc, (side("cx")?, side("cy")?), &mut blip)?
        } else {
            crate::group::drawing_from_wgp(find_local(&dom, "wgp")?, &mut blip)?.into_bytes()
        }
    };
    // Position and extent from the DrawingML container (§20.4.2.3 / §20.4.2.8).
    let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
    let mut img = loop {
        match r.read().ok()? {
            Event::Start(e) if name(&e) == b"drawing" => {
                break read_drawing_frame(&mut r, ctx, media).ok()?;
            }
            Event::Eof => return None,
            _ => {}
        }
    };
    for p in pictures {
        if let Some(part) = ctx.pkg.part(&p) {
            media
                .entry(p)
                .or_insert_with(|| Arc::new(part.data.clone()));
        }
    }
    let root = ctx.part.rsplit_once('/').map_or("/word", |(dir, _)| dir);
    let mut n = 1;
    let group = loop {
        let cand = bo_model::diagram::group_name(root, n);
        if !media.contains_key(&cand) {
            break cand;
        }
        n += 1;
    };
    media.insert(group.clone(), Arc::new(tree));
    media.extend(inks);
    img.media = group;
    img.shape = None;
    Some(img)
}

/// The media name of the ink part `name` holding `data`: its own, or one of ink's when it is none.
fn ink_key(
    name: &str,
    data: &[u8],
    ctx: &Ctx<'_>,
    media: &BTreeMap<String, Arc<Vec<u8>>>,
    more: &[(String, Arc<Vec<u8>>)],
) -> String {
    let mut key = name.to_owned();
    let mut n = 1;
    while !bo_model::ink::is_ink_name(&key)
        || (key != name
            && (ctx.pkg.part(&key).is_some()
                || media.get(&key).is_some_and(|b| b.as_slice() != data)
                || more.iter().any(|(k, b)| *k == key && b.as_slice() != data)))
    {
        key = bo_model::ink::ink_name("/word", n);
        n += 1;
    }
    key
}

/// Ink (`w14:contentPart`) in the XML of a `w:drawing` or `mc:AlternateContent`: its InkML part
/// is the frame's media (see the `ink` module).
fn drawing_ink(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Image> {
    let name_in_file = ctx.target(&crate::ink::content_part_rid(xml, &ctx.part)?)?;
    let data = &ctx.pkg.part(&name_in_file)?.data;
    if !crate::ink::is_ink(data) {
        return None;
    }
    // Position and extent from the DrawingML container (§20.4.2.3 / §20.4.2.8).
    let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
    let mut img = loop {
        match r.read().ok()? {
            Event::Start(e) if name(&e) == b"drawing" => {
                break read_drawing_frame(&mut r, ctx, media).ok()?;
            }
            Event::Eof => return None,
            _ => {}
        }
    };
    if img.width.0 < 0 || img.height.0 < 0 {
        return None;
    }
    let key = ink_key(&name_in_file, data, ctx, media, &[]);
    media
        .entry(key.clone())
        .or_insert_with(|| Arc::new(data.clone()));
    img.media = key;
    img.shape = None;
    img.format = None;
    Some(img)
}

/// A shape or text box (`wps:wsp`, else the VML fallback `w:pict`) in the XML of a
/// `w:drawing`, `mc:AlternateContent` or `w:pict` (see the `shape` module).
fn drawing_shape(
    xml: &str,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Option<Image> {
    use crate::shape::{find_local, shape_from_wsp, vml_shape};
    let dom = bo_drawingml::dom::parse(xml.as_bytes(), &ctx.part).ok()?;
    // Groups and canvases (wpg:wgp, wpc:wpc) not read above: use the VML fallback.
    let grouped = find_local(&dom, "wgp").is_some() || find_local(&dom, "wpc").is_some();
    let wsp = (!grouped).then(|| find_local(&dom, "wsp")).flatten();
    let mut img = if let Some(wsp) = wsp {
        // Position and extent from the DrawingML container (§20.4.2.3 / §20.4.2.8).
        let mut r = XmlReader::new(xml.as_bytes(), &ctx.part);
        let mut img = None;
        loop {
            match r.read().ok()? {
                Event::Start(e) if name(&e) == b"drawing" => {
                    img = read_drawing_frame(&mut r, ctx, media).ok();
                    break;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        let mut img = img?;
        let mut shape = shape_from_wsp(wsp, ctx.theme.as_deref());
        // Round 20: a picture fill names its media by relationship id.
        if let Some(st) = shape.style.as_deref_mut() {
            if let Some(p) = st.picture.as_mut() {
                let part = ctx
                    .target(&p.media)
                    .filter(|name| media.contains_key(name) || ctx.pkg.part(name).is_some());
                match part {
                    Some(name) => {
                        if !media.contains_key(&name) {
                            if let Some(data) = ctx.pkg.part(&name).map(|p| p.data.clone()) {
                                media.insert(name.clone(), Arc::new(data));
                            }
                        }
                        p.media = name;
                    }
                    None => st.picture = None,
                }
            }
            if st.is_empty() {
                shape.style = None;
            }
        }
        img.shape = Some(Box::new(shape));
        img
    } else {
        let pict = find_local(&dom, "pict")?;
        let (mut shape, w, h, anchor, rotation) = vml_shape(pict)?;
        // VML pictures (v:imagedata) stay verbatim unless they float, as picture
        // watermarks do (ECMA-376 Part 4, §19.1.2.11 imagedata).
        if find_local(pict, "imagedata").is_some() {
            let art = shape.art.as_mut()?;
            let media_name = ctx.target(art.picture.as_deref()?)?;
            // Signature lines (Part 4, §19.2.2.30 signatureline) are usually inline.
            if art.signature_line.is_none() {
                anchor.as_ref()?;
            }
            if !media.contains_key(&media_name) {
                let data = ctx.pkg.part(&media_name)?.data.clone();
                media.insert(media_name.clone(), Arc::new(data));
            }
            art.picture = Some(media_name);
        }
        Image {
            label: None,
            media: String::new(),
            width: w,
            height: h,
            anchor,
            crop: None,
            rotation,
            description: String::new(),
            shape: Some(Box::new(shape)),
            format: None,
            src: None,
            ole: None,
        }
    };
    if let Some(s) = img.shape.as_mut() {
        s.text = txbx_blocks(xml, ctx, media);
    }
    Some(img)
}

/// `distT` `distB` `distL` `distR` of an anchor or wrap element (§20.4.2.3, §20.4.2.17):
/// the attributes present replace `base`.
fn wrap_dist(e: &BytesStart<'_>, base: [Emu; 4]) -> [Emu; 4] {
    let mut d = base;
    for (i, a) in [b"distT", b"distB", b"distL", b"distR"]
        .into_iter()
        .enumerate()
    {
        if let Some(v) = int(e, a) {
            d[i] = Emu(v.max(0));
        }
    }
    d
}

/// `w:drawing` → picture (ECMA-376 Part 1, §20.4 DrawingML WordprocessingML Drawing).
fn read_drawing(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Option<Image>> {
    let img = read_drawing_frame(r, ctx, media)?;
    Ok(if img.media.is_empty() {
        None
    } else {
        Some(img)
    })
}

/// Placement (inline/anchor, extent, wrap) and picture data of a `w:drawing`; `media`
/// stays empty when it holds no picture (e.g. a shape).
fn read_drawing_frame(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Image> {
    let end = r.depth() - 1;
    let mut img = Image {
        label: None,
        media: String::new(),
        width: Emu(0),
        height: Emu(0),
        anchor: None,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        src: None,
        ole: None,
    };
    let mut anchor: Option<Anchor> = None;
    let mut in_polygon = false;
    let mut in_graphic = false;
    let mut in_align = false;
    let mut percent = PercentReader::default();
    let mut axis = 0u8; // 1 = positionH, 2 = positionV
                        // SmartArt ([MS-ODRAWXML] dgm:relIds): data model part relationship id.
    let mut diagram_data: Option<String> = None;
    loop {
        let ev = r.read()?;
        let (e, is_start) = match &ev {
            Event::Start(e) => (e.clone(), true),
            Event::Empty(e) => (e.clone(), false),
            Event::End(e) => {
                let n = e.local_name().as_ref().as_bytes().to_vec();
                if n == b"positionH" || n == b"positionV" {
                    axis = 0;
                }
                if n == b"wrapPolygon" {
                    in_polygon = false;
                }
                if n == b"align" {
                    in_align = false;
                }
                percent.end(&n);
                if r.depth() == end {
                    break;
                }
                continue;
            }
            Event::Text(t) if percent.wants_text() => {
                percent.text(unescape(t.as_ref()).trim());
                continue;
            }
            Event::Text(t) if axis != 0 => {
                let v = unescape(t.as_ref()).trim().to_owned();
                if let Some(a) = anchor.as_mut() {
                    if in_align {
                        // §20.4.2.1 / §20.4.2.2 align (ST_AlignH / ST_AlignV)
                        if axis == 1 {
                            a.h_align = Some(v);
                        } else {
                            a.v_align = Some(v);
                        }
                    } else if let Ok(v) = v.parse::<i64>() {
                        if axis == 1 {
                            a.x = Emu(v);
                        } else {
                            a.y = Emu(v);
                        }
                    }
                }
                continue;
            }
            Event::Eof => return Err(r.err("unexpected EOF in w:drawing").into()),
            _ => continue,
        };
        if is_start {
            percent.start(name(&e), attr(&e, b"relativeFrom"));
        }
        match name(&e) {
            // What follows is in the frame; an object there may have locks of its own.
            b"graphicData" => in_graphic = true,
            // §20.1.2.2.19 graphicFrameLocks (Lock aspect ratio)
            b"graphicFrameLocks" if !in_graphic => {
                img.set_lock_aspect(crate::frame::lock_aspect(&e));
            }
            // §20.4.2.3 anchor
            b"anchor" => {
                anchor = Some(Anchor {
                    h_relative: "column".into(),
                    v_relative: "paragraph".into(),
                    behind: attr(&e, b"behindDoc").is_some_and(|v| v == "1" || v == "true"),
                    dist: wrap_dist(&e, [Emu(0); 4]),
                    relative_height: attr(&e, b"relativeHeight")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                    flags: bo_model::AnchorFlags {
                        locked: attr(&e, b"locked").is_some_and(|v| v == "1" || v == "true"),
                        no_overlap: attr(&e, b"allowOverlap")
                            .is_some_and(|v| v == "0" || v == "false"),
                        out_of_cell: attr(&e, b"layoutInCell")
                            .is_some_and(|v| v == "0" || v == "false"),
                    },
                    ..Default::default()
                });
            }
            b"positionH" => {
                axis = 1;
                if let Some(a) = anchor.as_mut() {
                    a.h_relative = attr(&e, b"relativeFrom").unwrap_or_else(|| "column".into());
                }
            }
            b"positionV" => {
                axis = 2;
                if let Some(a) = anchor.as_mut() {
                    a.v_relative = attr(&e, b"relativeFrom").unwrap_or_else(|| "paragraph".into());
                }
            }
            b"wrapSquare" | b"wrapTight" | b"wrapThrough" | b"wrapTopAndBottom" | b"wrapNone" => {
                if let Some(a) = anchor.as_mut() {
                    a.wrap = match name(&e) {
                        b"wrapSquare" => Wrap::Square,
                        b"wrapTight" => Wrap::Tight,
                        b"wrapThrough" => Wrap::Through,
                        b"wrapTopAndBottom" => Wrap::TopAndBottom,
                        _ => Wrap::None,
                    };
                    // §20.4.3.7 ST_WrapText
                    a.wrap_text = match attr(&e, b"wrapText").as_deref() {
                        Some("left") => WrapText::Left,
                        Some("right") => WrapText::Right,
                        Some("largest") => WrapText::Largest,
                        _ => WrapText::BothSides,
                    };
                    a.dist = wrap_dist(&e, a.dist);
                }
            }
            // §20.4.2.16 wrapPolygon: its points (§20.4.2.14 start, §20.4.2.9 lineTo) and their bounding box.
            b"wrapPolygon" => in_polygon = is_start,
            b"start" | b"lineTo" if in_polygon => {
                if let (Some(a), Some(x), Some(y)) = (anchor.as_mut(), int(&e, b"x"), int(&e, b"y"))
                {
                    a.polygon_points.push((x, y));
                    a.polygon = Some(match a.polygon {
                        None => [x, y, x, y],
                        Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
                    });
                }
            }
            // §20.4.2.6 effectExtent of an anchor: the room its effects take (layout
            // round 14: square wrapping keeps text outside it).
            b"effectExtent" => {
                if let Some(a) = anchor.as_mut() {
                    a.effect =
                        [b"l", b"t", b"r", b"b"].map(|k| Emu(int(&e, k).unwrap_or(0).max(0)));
                }
            }
            // §20.4.2.7 extent
            b"extent" => {
                img.width = Emu(int(&e, b"cx").unwrap_or(0));
                img.height = Emu(int(&e, b"cy").unwrap_or(0));
            }
            // §20.4.2.5 docPr
            b"docPr" => {
                img.description = attr(&e, b"descr").unwrap_or_default();
                img.label = bo_model::ObjectLabel::read(
                    &attr(&e, b"name").unwrap_or_default(),
                    attr(&e, b"hidden").is_some_and(|v| matches!(v.as_str(), "1" | "true")),
                );
            }
            // §21.1.2.3.5 hlinkClick of the docPr (a picture repeats it in the graphic).
            b"hlinkClick" if !in_graphic => {
                let target = attr(&e, b"id")
                    .filter(|id| !id.is_empty())
                    .and_then(|id| ctx.external(&id).or_else(|| ctx.target(&id)));
                if let Some(target) = target {
                    img.set_link(Some(bo_model::ObjectLink {
                        target,
                        extra: bo_model::LinkExtra::new(
                            attr(&e, b"tooltip"),
                            attr(&e, b"tgtFrame"),
                        ),
                    }));
                }
            }
            // §20.1.8.13 blip
            b"blip" => {
                if let Some(target) = attr(&e, b"embed").and_then(|id| ctx.target(&id)) {
                    if let Some(p) = ctx.pkg.part(&target) {
                        media
                            .entry(target.clone())
                            .or_insert_with(|| Arc::new(p.data.clone()));
                    }
                    img.media = target;
                }
            }
            // [MS-ODRAWXML] a14:imgLayer@r:embed: the original picture of a removed
            // background (CORE-PIC-002), kept when it is a raster picture BlueOffice draws.
            b"imgLayer" => {
                if let Some(target) = attr(&e, b"embed").and_then(|id| ctx.target(&id)) {
                    let ext = target.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp") {
                        if let Some(p) = ctx.pkg.part(&target) {
                            media
                                .entry(target.clone())
                                .or_insert_with(|| Arc::new(p.data.clone()));
                            img.format.get_or_insert_with(Box::default).removal =
                                Some(Box::new(RemovedBackground {
                                    original: target,
                                    ..RemovedBackground::default()
                                }));
                        }
                    } else if let Some(p) = ctx.pkg.part(&target) {
                        // Layout round 12: an original BlueOffice cannot draw (an HD Photo
                        // `.wdp` under an artistic effect) is kept as a media part so that it
                        // is written back when the picture markup is written again.
                        media
                            .entry(target.clone())
                            .or_insert_with(|| Arc::new(p.data.clone()));
                        img.format.get_or_insert_with(Box::default).artistic =
                            Some(bo_model::picture_style::PicArtistic {
                                name: String::new(),
                                attrs: Vec::new(),
                                rendered: None,
                                original: Some(target),
                            });
                    }
                }
            }
            // [MS-ODRAWXML] asvg:svgBlip@r:embed: the SVG version of the picture (its
            // blip is the PNG fallback), CORE-PIC-001.
            b"svgBlip" => {
                if let Some(target) = attr(&e, b"embed").and_then(|id| ctx.target(&id)) {
                    if let Some(p) = ctx.pkg.part(&target) {
                        media
                            .entry(target.clone())
                            .or_insert_with(|| Arc::new(p.data.clone()));
                        img.format.get_or_insert_with(Box::default).svg = Some(target);
                    }
                }
            }
            // §20.1.8.55 srcRect
            b"srcRect" => {
                let g = |a: &[u8]| int(&e, a).unwrap_or(0) as i32;
                let c = [g(b"l"), g(b"t"), g(b"r"), g(b"b")];
                if c != [0; 4] {
                    img.crop = Some(c);
                }
            }
            // §20.1.7.6 xfrm
            b"xfrm" => img.rotation = int(&e, b"rot").unwrap_or(0) as i32,
            // ECMA-376 Part 1, §21.4.2.6 relIds (SmartArt parts).
            b"relIds" => diagram_data = attr(&e, b"dm"),
            // §21.2.2.27 chart / [MS-ODRAWXML] 2.24 cx:chart: the chart part is the frame's
            // "picture" (drawn by the shared chart renderer, kept verbatim).
            b"chart" if img.media.is_empty() => {
                if let Some(target) = attr(&e, b"id").and_then(|id| ctx.target(&id)) {
                    if let Some(p) = ctx
                        .pkg
                        .part(&target)
                        .filter(|p| bo_model::chart_part::is_chart_xml(&p.data))
                    {
                        media
                            .entry(target.clone())
                            .or_insert_with(|| Arc::new(p.data.clone()));
                        img.media = target;
                    }
                }
            }
            b"align" => in_align = is_start,
            // Text box content is read separately; its pictures are not the drawing's.
            b"txbx" | b"txbxContent" if is_start => r.skip_element()?,
            _ => {}
        }
    }
    img.anchor = anchor;
    percent.finish(&mut img);
    // SmartArt: show the pre-rendered drawing ([MS-ODRAWXML] §2.3.2 diagramDrawing,
    // referenced by `dsp:dataModelExt/@relId` of the data model part).
    if img.media.is_empty() {
        // Without a drawing part the data model itself is the "picture" (laid out when rendered);
        // either part is kept verbatim (an existing part is never rewritten on save).
        let part = diagram_data.as_deref().and_then(|dm| {
            diagram_drawing_part(ctx, dm)
                .filter(|d| ctx.pkg.part(d).is_some())
                .or_else(|| ctx.target(dm))
        });
        if let Some(part) = part {
            if let Some(p) = ctx.pkg.part(&part) {
                media
                    .entry(part.clone())
                    .or_insert_with(|| Arc::new(p.data.clone()));
                img.media = part;
            }
        }
    }
    Ok(img)
}

/// Percentages of a floating object while its frame is read ([MS-DOCX] `wp14:pctPosHOffset`,
/// `pctPosVOffset`, `sizeRelH` / `pctWidth`, `sizeRelV` / `pctHeight`). A position stands in an
/// `mc:Choice`; its `mc:Fallback` has the offset from the page, which the anchor keeps.
#[derive(Default)]
struct PercentReader {
    from: String,
    open: Option<&'static str>,
    found: bo_model::relative::Percents,
}

impl PercentReader {
    fn start(&mut self, el: &[u8], relative: Option<String>) {
        match el {
            b"positionH" | b"positionV" | b"sizeRelH" | b"sizeRelV" => {
                self.from = relative.unwrap_or_else(|| "margin".into());
            }
            b"pctPosHOffset" => self.open = Some("x"),
            b"pctPosVOffset" => self.open = Some("y"),
            b"pctWidth" => self.open = Some("width"),
            b"pctHeight" => self.open = Some("height"),
            _ => {}
        }
    }

    fn end(&mut self, el: &[u8]) {
        if el.starts_with(b"pct") {
            self.open = None;
        }
    }

    fn wants_text(&self) -> bool {
        self.open.is_some()
    }

    fn text(&mut self, v: &str) {
        let Ok(value) = v.parse::<i32>() else { return };
        let p = Some(bo_model::relative::Percent {
            relative: self.from.clone(),
            value,
            gave: Emu(0),
        });
        match self.open {
            Some("x") => self.found.x = p,
            Some("y") => self.found.y = p,
            // A size of 0 % is how the reference says that the size is not relative.
            Some("width") if value > 0 => self.found.width = p,
            Some("height") if value > 0 => self.found.height = p,
            _ => {}
        }
    }

    fn finish(self, img: &mut Image) {
        let mut p = self.found;
        let (w, h) = (img.width, img.height);
        let Some(a) = img.anchor.as_mut().filter(|_| !p.is_empty()) else {
            return;
        };
        for (p, gave) in [
            (&mut p.width, w),
            (&mut p.height, h),
            (&mut p.x, a.x),
            (&mut p.y, a.y),
        ] {
            if let Some(p) = p {
                p.gave = gave;
            }
        }
        a.percent = Some(Box::new(p));
    }
}

// ---------------------------------------------------------------- properties

type SectCtx<'c, 'p> = (
    &'c Ctx<'p>,
    &'c mut BTreeMap<String, Arc<Vec<u8>>>,
    &'c mut Option<Section>,
);

/// ECMA-376 Part 1, §17.3.1.26 pPr (Paragraph Properties).
fn read_ppr(r: &mut XmlReader<'_>, mut sect: Option<SectCtx<'_, '_>>) -> Result<ParaProps> {
    let mut p = ParaProps::default();
    children(r, |r, e, s, before| {
        match name(e) {
            b"pStyle" => p.style = attr(e, b"val"), // §17.3.1.27
            b"keepNext" => p.keep_next = Some(on_off(e)),
            b"keepLines" => p.keep_lines = Some(on_off(e)),
            b"pageBreakBefore" => p.page_break_before = Some(on_off(e)), // §17.3.1.23
            b"widowControl" => p.widow_control = Some(on_off(e)),
            // §17.3.1.2 autoSpaceDE, §17.3.1.3 autoSpaceDN.
            b"autoSpaceDE" => p.auto_space_de = Some(on_off(e)),
            b"autoSpaceDN" => p.auto_space_dn = Some(on_off(e)),
            b"contextualSpacing" => p.contextual_spacing = Some(on_off(e)),
            // §17.3.1.18 mirrorIndents
            b"mirrorIndents" => p.mirror_indents = Some(on_off(e)),
            // [MS-DOCX] 2.6.1.1 w15:collapsed (Collapsed by default)
            b"collapsed" => p.collapsed = Some(on_off(e)),
            b"bidi" => p.bidi = Some(on_off(e)), // §17.3.1.6
            // §17.3.1.35 suppressLineNumbers
            b"suppressLineNumbers" => p.suppress_line_numbers = Some(on_off(e)),
            // §17.3.1.34 suppressAutoHyphens
            b"suppressAutoHyphens" => p.suppress_auto_hyphens = Some(on_off(e)),
            // §17.3.1.32 snapToGrid
            b"snapToGrid" => p.snap_to_grid = Some(on_off(e)),
            // §17.3.1.11 framePr: a drop cap frame (§17.18.20 ST_DropCap drop / margin)
            // is modelled; other text frames stay verbatim.
            b"framePr" if matches!(attr(e, b"dropCap").as_deref(), Some("drop" | "margin")) => {
                p.frame = Some(FrameProps {
                    drop_cap: if attr(e, b"dropCap").as_deref() == Some("margin") {
                        DropCap::Margin
                    } else {
                        DropCap::Drop
                    },
                    lines: int(e, b"lines").unwrap_or(1).clamp(1, 10) as u8,
                    h_space: twips(e, b"hSpace").unwrap_or(Twips(0)),
                    text_anchor: attr(e, b"dropCap").as_deref() == Some("margin")
                        && attr(e, b"hAnchor").as_deref() == Some("text"),
                });
                if s {
                    r.skip_element()?;
                }
            }
            b"framePr" => {
                p.floating_frame = Some(Box::new(bo_model::FloatingFrame {
                    width: twips(e, b"w"),
                    height: twips(e, b"h"),
                    height_rule: attr(e, b"hRule"),
                    x: twips(e, b"x"),
                    y: twips(e, b"y"),
                    x_align: attr(e, b"xAlign"),
                    y_align: attr(e, b"yAlign"),
                    h_anchor: attr(e, b"hAnchor"),
                    v_anchor: attr(e, b"vAnchor"),
                    h_space: twips(e, b"hSpace"),
                    v_space: twips(e, b"vSpace"),
                    wrap: attr(e, b"wrap"),
                }));
                p.unknown.push(capture(r, s, before)?);
            }
            b"outlineLvl" => p.outline_level = int(e, b"val").map(|v| v.clamp(0, 9) as u8),
            // §17.3.1.19 numPr
            b"numPr" if s => {
                let (mut id, mut lvl) = (None, 0u8);
                children(r, |_, e, s, _| {
                    match name(e) {
                        b"numId" => id = int(e, b"val"),
                        b"ilvl" => lvl = int(e, b"val").unwrap_or(0).clamp(0, 8) as u8,
                        _ => {}
                    }
                    Ok(!s)
                })?;
                if let Some(id) = id {
                    p.num = Some(NumRef {
                        num_id: id as i32,
                        ilvl: lvl,
                    });
                }
            }
            // §17.3.1.13 jc
            b"jc" => p.align = align(attr(e, b"val").as_deref()).or(p.align),
            // §17.3.1.12 ind
            b"ind" => {
                p.indent_left = twips(e, b"left")
                    .or_else(|| twips(e, b"start"))
                    .or(p.indent_left);
                p.indent_right = twips(e, b"right")
                    .or_else(|| twips(e, b"end"))
                    .or(p.indent_right);
                if let Some(h) = twips(e, b"hanging") {
                    p.indent_first_line = Some(Twips(-h.0));
                } else if let Some(f) = twips(e, b"firstLine") {
                    p.indent_first_line = Some(f);
                }
            }
            // §17.3.1.33 spacing
            b"spacing" => {
                p.space_before = twips(e, b"before").or(p.space_before);
                p.space_after = twips(e, b"after").or(p.space_after);
                if let Some(line) = int(e, b"line") {
                    let line = measure(line).0;
                    p.line_spacing = Some(match attr(e, b"lineRule").as_deref() {
                        Some("exact") => LineSpacing::Exact(Twips(line.abs())),
                        Some("atLeast") => LineSpacing::AtLeast(Twips(line.abs())),
                        _ => LineSpacing::Auto(line.max(1) as u32),
                    });
                }
            }
            // §17.3.1.31 shd
            // §17.3.1.31 shd: fill, pattern (§17.18.78) and pattern colour.
            b"shd" => {
                p.shading = color_attr(e, b"fill");
                p.shading_theme = theme_attr(e, THEME_FILL);
                p.shading_pattern = shd_pattern(e);
            }
            // §17.3.1.24 pBdr
            b"pBdr" if s => p.borders = Some(read_borders(r)?),
            // §17.3.1.38 tabs
            b"tabs" if s => {
                let mut v = Vec::new();
                children(r, |_, e, s, _| {
                    if name(e) == b"tab" {
                        if let Some(pos) = twips(e, b"pos") {
                            v.push(TabStop {
                                pos,
                                align: match attr(e, b"val").as_deref() {
                                    Some("center") => TabAlign::Center,
                                    Some("right" | "end") => TabAlign::Right,
                                    Some("decimal") => TabAlign::Decimal,
                                    Some("bar") => TabAlign::Bar,
                                    Some("clear") => TabAlign::Clear,
                                    _ => TabAlign::Left,
                                },
                                leader: match attr(e, b"leader").as_deref() {
                                    Some("dot" | "middleDot") => TabLeader::Dot,
                                    Some("hyphen") => TabLeader::Hyphen,
                                    Some("underscore" | "heavy") => TabLeader::Underscore,
                                    _ => TabLeader::None,
                                },
                            });
                        }
                    }
                    Ok(!s)
                })?;
                p.tabs = Some(v);
            }
            // §17.6.17 sectPr in the paragraph mark ends a section.
            b"sectPr" if s && sect.is_some() => {
                if let Some((ctx, media, out)) = sect.as_mut() {
                    let sec = read_sect_pr(r, ctx, media, before)?;
                    **out = Some(sec);
                }
            }
            // §17.13.5.29 pPrChange: paragraph properties before a tracked change.
            b"pPrChange" => {
                let info = rev_info(e);
                let mut old = ParaProps::default();
                if s {
                    children(r, |r, e, s, _| {
                        if s && name(e) == b"pPr" {
                            old = read_ppr(r, None)?;
                            return Ok(true);
                        }
                        Ok(!s)
                    })?;
                }
                p.change = Some(Box::new(ParaPropsChange { info, old }));
            }
            // §17.3.1.29 rPr of the paragraph mark: its tracked insertion/deletion
            // (§17.13.5.16 ins, §17.13.5.15 del, moveFrom/moveTo) is modelled, the
            // remaining children are kept verbatim.
            b"rPr" if s => {
                let tag_end = r.pos();
                let mut kept = String::new();
                let mut last = tag_end;
                children(r, |r, e, s, at| {
                    let n = name(e);
                    if matches!(n, b"ins" | b"del" | b"moveFrom" | b"moveTo") {
                        let mark = RevMark {
                            info: rev_info(e),
                            moved: matches!(n, b"moveFrom" | b"moveTo"),
                        };
                        if matches!(n, b"ins" | b"moveTo") {
                            p.mark_ins = Some(mark);
                        } else {
                            p.mark_del = Some(mark);
                        }
                        if s {
                            r.skip_element()?;
                        }
                    } else if n == b"lang" {
                        // §17.3.2.20 lang of the paragraph mark.
                        p.mark_lang = Some(read_lang(e));
                        if s {
                            r.skip_element()?;
                        }
                    } else if n == b"noProof" {
                        // §17.3.2.21 noProof of the paragraph mark.
                        p.mark_no_proof = Some(on_off(e));
                        if s {
                            r.skip_element()?;
                        }
                    } else {
                        kept.push_str(&capture(r, s, at)?.xml);
                    }
                    last = r.pos();
                    Ok(true)
                })?;
                let close = r.slice(last, r.pos());
                let close = close.trim_start();
                // An rPr that only held modelled children is regenerated from them.
                let modelled = p.mark_ins.is_some()
                    || p.mark_del.is_some()
                    || p.mark_lang.is_some()
                    || p.mark_no_proof.is_some();
                // The mark's font and size give a line without text its height
                // (§17.3.1.29): read them as run properties too.
                if !kept.is_empty() {
                    let xml = format!("<w:rPr>{kept}</w:rPr>");
                    let mut mr = XmlReader::new(xml.as_bytes(), "w:pPr/w:rPr");
                    if let Ok(Event::Start(_)) = mr.read() {
                        if let Ok(rp) = read_rpr(&mut mr) {
                            p.mark_run = Some(Box::new(rp));
                        }
                    }
                }
                if !kept.is_empty() || !modelled {
                    let xml = format!("{}{kept}{close}", r.slice(before, tag_end));
                    p.unknown.push(Raw::new(xml, 0));
                }
            }
            _ => {
                let raw = capture(r, s, before)?;
                p.unknown.push(raw);
            }
        }
        Ok(true)
    })?;
    Ok(p)
}

/// Pattern of a `w:shd` (§17.3.5 CT_Shd): `None` for a plain `clear` fill.
fn shd_pattern(e: &BytesStart<'_>) -> Option<bo_model::run_fx::ShadingPattern> {
    let val = attr(e, b"val").unwrap_or_else(|| "clear".into());
    let color = color_attr(e, b"color");
    (val != "clear" || color.is_some()).then(|| bo_model::run_fx::ShadingPattern {
        val,
        color,
        theme: theme_attr(e, THEME_COLOR),
    })
}

fn read_border(e: &BytesStart<'_>) -> Border {
    Border {
        style: attr(e, b"val").unwrap_or_else(|| "single".into()),
        size: int(e, b"sz").unwrap_or(4).max(0) as u32,
        color: color_attr(e, b"color"),
        theme: theme_attr(e, THEME_COLOR),
        space: int(e, b"space").unwrap_or(0).max(0) as u32,
        // §17.18.2 CT_Border w:shadow / w:frame (ST_OnOff).
        shadow: attr(e, b"shadow").is_some_and(|v| on_off_value(&v)),
        frame: attr(e, b"frame").is_some_and(|v| on_off_value(&v)),
    }
}

/// Border containers (§17.3.1.24 pBdr, §17.4.39 tblBorders, §17.4.66 tcBorders).
fn read_borders(r: &mut XmlReader<'_>) -> Result<Borders> {
    read_borders_diag(r).map(|(b, _)| b)
}

/// Border container with the cell diagonals (§17.4.80 tl2br, §17.4.79 tr2bl).
fn read_borders_diag(r: &mut XmlReader<'_>) -> Result<(Borders, [Option<Border>; 2])> {
    let mut b = Borders::default();
    let mut d: [Option<Border>; 2] = [None, None];
    children(r, |_, e, s, _| {
        let v = Some(read_border(e));
        match name(e) {
            b"tl2br" => d[0] = v,
            b"tr2bl" => d[1] = v,
            b"top" => b.top = v,
            b"left" | b"start" => b.left = v,
            b"bottom" => b.bottom = v,
            b"right" | b"end" => b.right = v,
            b"insideH" | b"between" => b.inside_h = v,
            b"insideV" => b.inside_v = v,
            _ => {}
        }
        Ok(!s)
    })?;
    Ok((b, d))
}

/// ECMA-376 Part 1, §17.3.2.20 lang (`ST_Lang` tags for Latin, East Asian and complex script text).
fn read_lang(e: &BytesStart<'_>) -> Lang {
    Lang {
        val: attr(e, b"val"),
        east_asia: attr(e, b"eastAsia"),
        bidi: attr(e, b"bidi"),
    }
}

/// ECMA-376 Part 1, §17.3.2.28 rPr (Run Properties).
fn read_rpr(r: &mut XmlReader<'_>) -> Result<RunProps> {
    let mut p = RunProps::default();
    children(r, |r, e, s, before| {
        // [MS-DOCX] w14 run extensions (text effects, OpenType typography).
        if e.name().prefix().is_some_and(|x| x.as_ref() == "w14") {
            let raw = capture(r, s, before)?;
            let mut fx = p.effects.take().map(|b| *b).unwrap_or_default();
            if !crate::textfx::read_w14(&raw.xml, &mut fx) {
                p.unknown.push(raw);
            }
            p.effects = (!fx.is_empty()).then(|| Box::new(fx));
            return Ok(true);
        }
        match name(e) {
            b"rStyle" => p.style = attr(e, b"val"),
            // §17.3.2.26 rFonts
            b"rFonts" => {
                p.font = attr(e, b"ascii");
                p.font_h_ansi = attr(e, b"hAnsi");
                // §17.18.96 ST_Theme: theme fonts win over the explicit names.
                p.theme_ascii = attr(e, b"asciiTheme");
                p.theme_h_ansi = attr(e, b"hAnsiTheme");
                p.font_east_asia = attr(e, b"eastAsia");
                p.font_cs = attr(e, b"cs");
                p.theme_east_asia = attr(e, b"eastAsiaTheme");
                p.theme_cs = attr(e, b"cstheme");
                if p.font.is_none() && p.theme_ascii.is_none() {
                    // hAnsi alone: it also fills the ascii slot of the model.
                    p.font = p.font_h_ansi.take();
                    p.theme_ascii = p.theme_h_ansi.take();
                } else if (&p.font_h_ansi, &p.theme_h_ansi) == (&p.font, &p.theme_ascii) {
                    // Same as ascii: the model's "ascii stands for both".
                    p.font_h_ansi = None;
                    p.theme_h_ansi = None;
                }
                p.font_hint = attr(e, b"hint"); // §17.18.42 ST_Hint
                if s {
                    r.skip_element()?;
                }
                let _ = before;
            }
            // §17.3.2.38 sz
            b"sz" => {
                if let Some(v) = int(e, b"val") {
                    p.size = Some(HalfPoints(v.clamp(1, 3276) as u32));
                }
            }
            b"b" => p.bold = Some(on_off(e)),        // §17.3.2.1
            b"i" => p.italic = Some(on_off(e)),      // §17.3.2.16
            b"strike" => p.strike = Some(on_off(e)), // §17.3.2.37
            b"dstrike" => p.double_strike = Some(on_off(e)), // §17.3.2.9
            b"caps" => p.caps = Some(on_off(e)),     // §17.3.2.5
            b"smallCaps" => p.small_caps = Some(on_off(e)), // §17.3.2.33
            b"vanish" => p.hidden = Some(on_off(e)), // §17.3.2.41
            // §17.3.2.40 u
            b"u" => {
                // §17.18.99 ST_Underline (absent val = single)
                p.underline =
                    Some(attr(e, b"val").map_or(Underline::Single, |v| Underline::parse(&v)));
                // §17.3.2.40 u @w:color (ST_HexColor; `auto` = the text colour).
                p.underline_color = color_attr(e, b"color");
                p.underline_theme = theme_attr(e, THEME_COLOR);
            }
            b"rtl" => p.rtl = Some(on_off(e)),    // §17.3.2.30
            b"cs" => p.complex = Some(on_off(e)), // §17.3.2.7
            b"lang" => {
                p.lang = Some(read_lang(e));
                if s {
                    r.skip_element()?;
                }
            }
            b"noProof" => p.no_proof = Some(on_off(e)), // §17.3.2.21
            // §17.3.2.6 color
            b"color" => {
                if let Some(c) = color_attr(e, b"val") {
                    p.color = Some(c);
                } else if attr(e, b"val").as_deref() == Some("auto") {
                    p.color = Some(Color::BLACK);
                }
                p.theme_color = theme_attr(e, THEME_COLOR);
            }
            b"highlight" => {
                p.highlight = attr(e, b"val").as_deref().and_then(Color::from_highlight);
            } // §17.3.2.15
            // §17.3.2.32 shd: fill, plus the pattern (§17.18.78 ST_Shd) and its colour.
            b"shd" => {
                p.shading = color_attr(e, b"fill");
                p.shading_theme = theme_attr(e, THEME_FILL);
                if let Some(pat) = shd_pattern(e) {
                    p.shading_pattern = Some(pat);
                }
            }
            b"outline" => p.outline = Some(on_off(e)), // §17.3.2.23
            b"shadow" => p.shadow = Some(on_off(e)),   // §17.3.2.31
            b"emboss" => p.emboss = Some(on_off(e)),   // §17.3.2.13
            b"imprint" => p.imprint = Some(on_off(e)), // §17.3.2.18
            // §17.3.2.24 position (ST_SignedHpsMeasure)
            b"position" => p.position = int(e, b"val").map(|v| v.clamp(-3168, 3168) as i32),
            // §17.3.2.43 w (ST_TextScale, 1–600 percent)
            b"w" => {
                p.scale = attr(e, b"val")
                    .and_then(|v| v.trim().trim_end_matches('%').parse::<f64>().ok())
                    .map(|v| v.clamp(1.0, 600.0) as u32);
            }
            b"bdr" => p.border = Some(read_border(e)), // §17.3.2.4
            // §17.3.2.10 eastAsianLayout
            b"eastAsianLayout" => {
                let flag = |a: &[u8]| attr(e, a).map(|v| on_off_value(&v));
                p.east_asian = Some(bo_model::run_fx::EastAsianLayout {
                    id: int(e, b"id"),
                    combine: flag(b"combine"),
                    combine_brackets: attr(e, b"combineBrackets"),
                    vert: flag(b"vert"),
                    vert_compress: flag(b"vertCompress"),
                });
            }
            // §17.3.2.42 vertAlign
            b"vertAlign" => {
                p.vert_align = match attr(e, b"val").as_deref() {
                    Some("superscript") => Some(VertAlign::Superscript),
                    Some("subscript") => Some(VertAlign::Subscript),
                    _ => Some(VertAlign::Baseline),
                };
            }
            b"spacing" => p.spacing = twips(e, b"val"), // §17.3.2.35
            b"kern" => p.kern = int(e, b"val").map(|v| HalfPoints(v.max(0) as u32)), // §17.3.2.19
            // §17.13.5.31 rPrChange: the run properties before a tracked formatting change.
            b"rPrChange" => {
                let info = rev_info(e);
                let mut old = RunProps::default();
                if s {
                    children(r, |r, e, s, _| {
                        if s && name(e) == b"rPr" {
                            old = read_rpr(r)?;
                            return Ok(true);
                        }
                        Ok(!s)
                    })?;
                }
                p.change = Some(Box::new(RunPropsChange { info, old }));
            }
            _ => {
                let raw = capture(r, s, before)?;
                p.unknown.push(raw);
            }
        }
        Ok(true)
    })?;
    Ok(p)
}

// ---------------------------------------------------------------- tables

fn table_width(e: &BytesStart<'_>) -> Option<TableWidth> {
    let w = int(e, b"w").unwrap_or(0);
    match attr(e, b"type").as_deref() {
        Some("pct") => {
            let raw = attr(e, b"w").unwrap_or_default();
            // §17.18.90: either fiftieths of a percent or "NN%".
            if let Some(p) = raw.strip_suffix('%') {
                p.parse::<f64>()
                    .ok()
                    .map(|v| TableWidth::Pct((v * 50.0) as u32))
            } else {
                Some(TableWidth::Pct(w.max(0) as u32))
            }
        }
        Some("auto" | "nil") => Some(TableWidth::Auto),
        _ => Some(TableWidth::Dxa(measure(w))),
    }
}

/// §17.4.60 tblPr
fn read_tblpr(r: &mut XmlReader<'_>) -> Result<TableProps> {
    let mut t = TableProps::default();
    children(r, |r, e, s, before| {
        match name(e) {
            b"tblStyle" => t.style = attr(e, b"val"),
            b"tblW" => t.width = table_width(e),
            b"jc" => t.align = align(attr(e, b"val").as_deref()),
            b"tblInd" => t.indent = twips(e, b"w"),
            b"tblBorders" if s => t.borders = Some(read_borders(r)?),
            b"tblLayout" => t.fixed_layout = attr(e, b"type").as_deref() == Some("fixed"),
            // ECMA-376 Part 1, §17.4.58 tblpPr (floating table position).
            b"tblpPr" => {
                let tw = |a: &[u8]| twips(e, a).unwrap_or(Twips(0));
                t.float = Some(TableFloat {
                    left_from_text: tw(b"leftFromText"),
                    right_from_text: tw(b"rightFromText"),
                    top_from_text: tw(b"topFromText"),
                    bottom_from_text: tw(b"bottomFromText"),
                    horz_anchor: attr(e, b"horzAnchor"),
                    vert_anchor: attr(e, b"vertAnchor"),
                    x: tw(b"tblpX"),
                    x_align: attr(e, b"tblpXSpec"),
                    y: tw(b"tblpY"),
                    y_align: attr(e, b"tblpYSpec"),
                });
                return Ok(!s);
            }
            // ECMA-376 Part 1, §17.4.56 tblOverlap.
            b"tblOverlap" => {
                t.overlap = attr(e, b"val");
                return Ok(!s);
            }
            // ECMA-376 Part 1, §17.4.63 tblCaption / §17.4.58 tblDescription (alt text).
            b"tblCaption" => {
                t.caption = attr(e, b"val");
                return Ok(!s);
            }
            b"tblDescription" => {
                t.description = attr(e, b"val");
                return Ok(!s);
            }
            // §17.13.5.34 tblPrChange
            b"tblPrChange" if s => {
                let info = rev_info(e);
                let mut old = TableProps::default();
                children(r, |r, e, s, _| {
                    if s && name(e) == b"tblPr" {
                        old = read_tblpr(r)?;
                        return Ok(true);
                    }
                    Ok(!s)
                })?;
                t.change = Some(Box::new(TablePropsChange { info, old }));
            }
            b"tblCellMar" if s => {
                let (mut l, mut rr) = (Twips(108), Twips(108));
                let (mut top, mut bottom) = (None, None);
                children(r, |_, e, s, _| {
                    match name(e) {
                        b"left" | b"start" => l = twips(e, b"w").unwrap_or(l),
                        b"right" | b"end" => rr = twips(e, b"w").unwrap_or(rr),
                        b"top" => top = twips(e, b"w"),
                        b"bottom" => bottom = twips(e, b"w"),
                        _ => {}
                    }
                    Ok(!s)
                })?;
                t.cell_margin = Some((l, rr));
                // §17.4.42: top / bottom margins (0 when absent).
                if top.is_some() || bottom.is_some() {
                    t.cell_margin_vertical =
                        Some((top.unwrap_or(Twips(0)), bottom.unwrap_or(Twips(0))));
                }
            }
            _ => t.unknown.push(capture(r, s, before)?),
        }
        Ok(true)
    })?;
    Ok(t)
}

/// §17.4.38 tbl
fn read_table(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Table> {
    let mut t = Table::default();
    children(r, |r, e, s, _| {
        match name(e) {
            b"tblPr" if s => t.props = read_tblpr(r)?,
            b"tblGrid" if s => {
                children(r, |r, e, s, _| {
                    match name(e) {
                        b"gridCol" => t.grid.push(twips(e, b"w").unwrap_or(Twips(0))),
                        // §17.13.5.33 tblGridChange: the previous tblGrid.
                        b"tblGridChange" if s => {
                            let info = rev_info(e);
                            let mut old = Vec::new();
                            children(r, |r, e, s, _| {
                                if s && name(e) == b"tblGrid" {
                                    children(r, |_, e, s, _| {
                                        if name(e) == b"gridCol" {
                                            old.push(twips(e, b"w").unwrap_or(Twips(0)));
                                        }
                                        Ok(!s)
                                    })?;
                                    return Ok(true);
                                }
                                Ok(!s)
                            })?;
                            t.grid_change = Some(Box::new(GridChange { info, old }));
                            return Ok(true);
                        }
                        _ => {}
                    }
                    Ok(!s)
                })?;
            }
            // §17.4.79 tr
            b"tr" if s => t.rows.push(read_row(r, ctx, media)?),
            // §17.5.2.32 sdt around rows (CT_SdtRow): a repeating section of rows, …
            b"sdt" if s => t.rows.extend(read_row_sdt(r, ctx, media)?),
            _ => return Ok(!s),
        }
        Ok(true)
    })?;
    if t.grid.is_empty() {
        let cols = t
            .rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| c.props.grid_span.max(1) as usize)
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(1);
        t.grid = vec![Twips(9000 / cols.max(1) as i32); cols];
    }
    // The cells of a row are there whatever it says to leave empty.
    for row in &mut t.rows {
        let spans = row.cells.iter().map(|c| c.props.grid_span.max(1)).sum();
        let room = (t.grid.len() as u32).saturating_sub(spans);
        let props = &mut row.props;
        props.before.cols = props.before.cols.min(room);
        props.after.cols = props.after.cols.min(room - props.before.cols);
    }
    Ok(t)
}

/// Columns of a gridBefore / gridAfter.
fn grid_skip(e: &BytesStart<'_>) -> u32 {
    int(e, b"val").unwrap_or(0).clamp(0, 64) as u32
}

/// §17.4.79 tr.
fn read_row(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Row> {
    let mut row = Row::default();
    children(r, |r, e, s, before| {
        match name(e) {
            b"trPr" if s => {
                children(r, |r, e, s, before| {
                    match name(e) {
                        b"tblHeader" => row.props.header = on_off(e),
                        // §17.13.5.19 ins / §17.13.5.12 del (tracked rows)
                        b"ins" => {
                            row.props.ins = Some(RevMark {
                                info: rev_info(e),
                                moved: false,
                            });
                            return Ok(!s);
                        }
                        b"del" => {
                            row.props.del = Some(RevMark {
                                info: rev_info(e),
                                moved: false,
                            });
                            return Ok(!s);
                        }
                        b"cantSplit" => row.props.cant_split = on_off(e),
                        b"trHeight" => row.props.height = tr_height(e),
                        // §17.4.15 gridBefore, §17.4.14 gridAfter (cut to the grid by `read_table`)
                        b"gridBefore" => row.props.before.cols = grid_skip(e),
                        b"gridAfter" => row.props.after.cols = grid_skip(e),
                        b"wBefore" => row.props.before.width = table_width(e),
                        b"wAfter" => row.props.after.width = table_width(e),
                        // §17.13.5.37 trPrChange (previous CT_TrPrBase)
                        b"trPrChange" if s => {
                            let mut ch = RowPropsChange {
                                info: rev_info(e),
                                ..RowPropsChange::default()
                            };
                            children(r, |r, e, s, _| {
                                if s && name(e) == b"trPr" {
                                    children(r, |_, e, s, _| {
                                        match name(e) {
                                            b"tblHeader" => ch.header = on_off(e),
                                            b"cantSplit" => ch.cant_split = on_off(e),
                                            b"trHeight" => ch.height = tr_height(e),
                                            _ => {}
                                        }
                                        Ok(!s)
                                    })?;
                                    return Ok(true);
                                }
                                Ok(!s)
                            })?;
                            row.props.change = Some(Box::new(ch));
                        }
                        _ => row.props.unknown.push(capture(r, s, before)?),
                    }
                    Ok(true)
                })?;
            }
            // §17.4.66 tc
            b"tc" if s => row.cells.push(read_tc(r, ctx, media)?),
            // §17.5.2.32 sdt around a cell (CT_SdtCell): the cell with its control.
            b"sdt" if s => row.cells.extend(read_cell_sdt(r, ctx, media)?),
            _ => {
                let raw = capture(r, s, before)?;
                row.props.unknown.push(raw);
            }
        }
        Ok(true)
    })?;
    fold_h_merge(&mut row);
    Ok(row)
}

/// §17.4.66 tc (the reader is inside its start tag).
fn read_tc(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Cell> {
    let mut cell = Cell::default();
    let end = r.depth() - 1;
    loop {
        let before = r.pos();
        match r.read()? {
            Event::Start(e) if name(&e) == b"tcPr" => {
                cell.props = read_tcpr(r)?;
            }
            Event::Start(e) => {
                let mut sect = None;
                cell.blocks
                    .extend(read_block(r, &e, ctx, media, before, &mut sect)?);
            }
            Event::Empty(e) => {
                let raw = Raw::new(r.slice(before, r.pos()), 0);
                if name(&e) == b"p" {
                    let mut p = Paragraph::default();
                    p.src = Some(Raw::new(raw.xml, p.content_fingerprint()));
                    cell.blocks.push(Block::Paragraph(p));
                } else if name(&e) != b"tcPr" {
                    cell.blocks.push(Block::Opaque(raw));
                }
            }
            Event::End(_) if r.depth() == end => break,
            Event::Eof => return Err(r.err("unexpected EOF in w:tc").into()),
            _ => {}
        }
    }
    crate::story_end::close(&mut cell.blocks);
    Ok(cell)
}

/// §17.5.2.32 sdt around table cells (`CT_SdtCell` / `CT_SdtContentCell`): its cells, each
/// keeping the control (outermost first). Measured layout round 14 (r14-25): a content
/// control added to a whole cell wraps the `w:tc`; the cell was dropped before.
fn read_cell_sdt(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Vec<Cell>> {
    if r.depth() > MAX_WRAPPER_DEPTH {
        return Err(r.err("content controls nested too deeply").into());
    }
    let mut cc = None;
    let mut cells: Vec<Cell> = Vec::new();
    children(r, |r, e, s, at| match name(e) {
        b"sdtPr" => {
            let raw = capture(r, s, at)?;
            cc = Some(parse_sdt_pr(&raw.xml, true));
            Ok(true)
        }
        b"sdtContent" if s => {
            // The cells are read by the row reader: wrap them in a row of their own.
            let mut row = Row::default();
            children(r, |r, e, s, _| match name(e) {
                b"tc" if s => {
                    row.cells.push(read_tc(r, ctx, media)?);
                    Ok(true)
                }
                b"sdt" if s => {
                    row.cells.extend(read_cell_sdt(r, ctx, media)?);
                    Ok(true)
                }
                _ => Ok(!s),
            })?;
            cells = row.cells;
            Ok(true)
        }
        _ => Ok(!s),
    })?;
    if let Some(cc) = cc {
        for c in &mut cells {
            c.props.controls.insert(0, cc.clone());
        }
    }
    Ok(cells)
}

/// §17.5.2.32 sdt around table rows (`CT_SdtRow` / `CT_SdtContentRow`): its rows, the control
/// opening before the first and closing after the last (nested controls inside it, e.g. the
/// items of a [MS-DOCX] w15:repeatingSection). A control holding no row is dropped.
fn read_row_sdt(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Vec<Row>> {
    if r.depth() > MAX_WRAPPER_DEPTH {
        return Err(r.err("content controls nested too deeply").into());
    }
    let mut cc = None;
    let mut rows: Vec<Row> = Vec::new();
    children(r, |r, e, s, at| match name(e) {
        b"sdtPr" => {
            let raw = capture(r, s, at)?;
            cc = Some(parse_sdt_pr(&raw.xml, true));
            Ok(true)
        }
        b"sdtContent" if s => {
            children(r, |r, e, s, _| match name(e) {
                b"tr" if s => {
                    rows.push(read_row(r, ctx, media)?);
                    Ok(true)
                }
                b"sdt" if s => {
                    rows.extend(read_row_sdt(r, ctx, media)?);
                    Ok(true)
                }
                _ => Ok(!s),
            })?;
            Ok(true)
        }
        _ => Ok(!s),
    })?;
    if let (Some(cc), Some(first)) = (cc, rows.first_mut()) {
        first.props.controls.insert(0, cc);
        if let Some(last) = rows.last_mut() {
            last.props.controls_end = last.props.controls_end.saturating_add(1);
        }
    }
    Ok(rows)
}

/// `w:hMerge` of a cell (§17.4.22, legacy horizontal merge): `Some(true)` = restart,
/// `Some(false)` = continue (the default value).
fn h_merge_of(c: &Cell) -> Option<bool> {
    c.props.unknown.iter().find_map(|r| {
        let x = r.xml.trim_start();
        let rest = x.strip_prefix('<')?;
        let local = rest.split([' ', '/', '>']).next()?;
        (local.rsplit(':').next() == Some("hMerge")).then(|| x.contains("\"restart\""))
    })
}

/// Fold legacy horizontal merges (§17.4.22 hMerge) into `gridSpan` (§17.4.17): a
/// continuing cell is absorbed by the cell before it, so layout and editing only see
/// the modern form. Unchanged tables are still written from their source XML.
fn fold_h_merge(row: &mut Row) {
    if !row.cells.iter().any(|c| h_merge_of(c).is_some()) {
        return;
    }
    let mut out: Vec<Cell> = Vec::with_capacity(row.cells.len());
    for mut c in std::mem::take(&mut row.cells) {
        let hm = h_merge_of(&c);
        c.props.unknown.retain(|r| !r.xml.contains("hMerge"));
        match (hm, out.last_mut()) {
            (Some(false), Some(prev)) => {
                prev.props.grid_span += c.props.grid_span.max(1);
                if let (Some(TableWidth::Dxa(a)), Some(TableWidth::Dxa(b))) =
                    (prev.props.width, c.props.width)
                {
                    prev.props.width = Some(TableWidth::Dxa(Twips(a.0.saturating_add(b.0))));
                }
                // Text left in a continuing cell joins the merged cell.
                let has_text = c
                    .blocks
                    .iter()
                    .any(|b| b.as_paragraph().is_none_or(|p| !p.plain_text().is_empty()));
                if has_text {
                    prev.blocks.extend(c.blocks);
                }
            }
            _ => out.push(c),
        }
    }
    row.cells = out;
}

/// §17.4.81 trHeight (`hRule` §17.18.37; `auto` is read as at least).
fn tr_height(e: &BytesStart<'_>) -> Option<(Twips, HeightRule)> {
    twips(e, b"val").map(|h| {
        (
            h,
            if attr(e, b"hRule").as_deref() == Some("exact") {
                HeightRule::Exact
            } else {
                HeightRule::AtLeast
            },
        )
    })
}

/// §17.4.70 tcPr
fn read_tcpr(r: &mut XmlReader<'_>) -> Result<CellProps> {
    let mut c = CellProps::default();
    children(r, |r, e, s, before| {
        match name(e) {
            b"tcW" => c.width = table_width(e),
            b"gridSpan" => c.grid_span = int(e, b"val").unwrap_or(1).clamp(1, 64) as u32,
            b"vMerge" => {
                c.v_merge = Some(if attr(e, b"val").as_deref() == Some("restart") {
                    VMerge::Restart
                } else {
                    VMerge::Continue
                });
            }
            // §17.4.32 shd: fill, pattern (§17.18.78) and pattern colour.
            b"shd" => {
                c.shading = color_attr(e, b"fill");
                c.shading_theme = theme_attr(e, THEME_FILL);
                c.shading_pattern = shd_pattern(e);
            }
            b"tcBorders" if s => {
                let (b, d) = read_borders_diag(r)?;
                c.diagonals = d;
                c.borders = (!b.is_empty() || c.diagonals.iter().all(Option::is_none)).then_some(b);
            }
            // §17.13.5.4 cellIns / §17.13.5.3 cellDel
            n @ (b"cellIns" | b"cellDel") => {
                let m = RevMark {
                    info: rev_info(e),
                    moved: false,
                };
                if n == b"cellIns" {
                    c.ins = Some(m);
                } else {
                    c.del = Some(m);
                }
                return Ok(!s);
            }
            // §17.13.5.6 cellMerge (§17.18.1 ST_AnnotationVMerge: rest / cont)
            b"cellMerge" => {
                let vm = |a: &[u8]| match attr(e, a).as_deref() {
                    Some("rest") => Some(VMerge::Restart),
                    Some("cont") => Some(VMerge::Continue),
                    _ => None,
                };
                c.merge = Some(Box::new(CellMerge {
                    info: rev_info(e),
                    v_merge: vm(b"vMerge"),
                    v_merge_orig: vm(b"vMergeOrig"),
                }));
                return Ok(!s);
            }
            // §17.13.5.36 tcPrChange
            b"tcPrChange" if s => {
                let info = rev_info(e);
                let mut old = CellProps::default();
                children(r, |r, e, s, _| {
                    if s && name(e) == b"tcPr" {
                        old = read_tcpr(r)?;
                        return Ok(true);
                    }
                    Ok(!s)
                })?;
                c.change = Some(Box::new(CellPropsChange { info, old }));
            }
            b"vAlign" => {
                c.v_align = match attr(e, b"val").as_deref() {
                    Some("center") => Some(CellVAlign::Center),
                    Some("bottom") => Some(CellVAlign::Bottom),
                    _ => Some(CellVAlign::Top),
                };
            }
            // ECMA-376 Part 1, §17.4.72 textDirection (§17.18.93 ST_TextDirection).
            b"textDirection"
                if attr(e, b"val")
                    .as_deref()
                    .and_then(TextDirection::parse)
                    .is_some() =>
            {
                c.text_direction = attr(e, b"val").as_deref().and_then(TextDirection::parse);
                return Ok(!s);
            }
            _ => c.unknown.push(capture(r, s, before)?),
        }
        Ok(true)
    })?;
    Ok(c)
}

// ---------------------------------------------------------------- sections

/// ECMA-376 Part 1, §17.6.17 sectPr.
fn read_sect_pr(
    r: &mut XmlReader<'_>,
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
    before: usize,
) -> Result<Section> {
    let mut s = Section::default();
    let mut hf: Vec<(bool, String, String)> = Vec::new(); // (is_header, type, rId)
    children(r, |rr, e, st, _| {
        match name(e) {
            // §17.10.5 headerReference / §17.10.3 footerReference
            n @ (b"headerReference" | b"footerReference") => {
                if let Some(id) = attr(e, b"id") {
                    hf.push((
                        n == b"headerReference",
                        attr(e, b"type").unwrap_or_else(|| "default".into()),
                        id,
                    ));
                }
            }
            // §17.6.13 pgSz
            b"pgSz" => {
                s.page.width = twips(e, b"w").filter(|t| t.0 > 0).unwrap_or(s.page.width);
                s.page.height = twips(e, b"h").filter(|t| t.0 > 0).unwrap_or(s.page.height);
            }
            // §17.6.11 pgMar
            b"pgMar" => {
                let p = &mut s.page;
                p.margin_top = twips(e, b"top").map_or(p.margin_top, |t| Twips(t.0.abs()));
                p.margin_bottom = twips(e, b"bottom").map_or(p.margin_bottom, |t| Twips(t.0.abs()));
                p.margin_left = twips(e, b"left").unwrap_or(p.margin_left);
                p.margin_right = twips(e, b"right").unwrap_or(p.margin_right);
                p.header = twips(e, b"header").unwrap_or(p.header);
                p.footer = twips(e, b"footer").unwrap_or(p.footer);
                s.layout.gutter = twips(e, b"gutter").map_or(Twips(0), |t| Twips(t.0.max(0)));
            }
            // §17.6.23 vAlign of the section's pages
            b"vAlign" => {
                s.layout.v_align =
                    bo_model::PageVAlign::parse(attr(e, b"val").as_deref().unwrap_or(""));
            }
            // §17.6.4 cols
            b"cols" => {
                let mut cols = Columns {
                    count: int(e, b"num").unwrap_or(1).clamp(1, 45) as u16,
                    space: twips(e, b"space").unwrap_or(Twips(720)),
                    // §17.6.4 @w:sep
                    separator: attr(e, b"sep").is_some_and(|v| on_off_value(&v)),
                    cols: Vec::new(),
                };
                // §17.6.4 @w:equalWidth false: one §17.6.3 col (w, space) per column.
                let equal = attr(e, b"equalWidth").is_none_or(|v| on_off_value(&v));
                if st {
                    let mut defs = Vec::new();
                    children(rr, |_, e, st, _| {
                        if name(e) == b"col" {
                            defs.push(ColumnDef {
                                width: twips(e, b"w").unwrap_or(Twips(0)),
                                space: twips(e, b"space").unwrap_or(Twips(0)),
                            });
                        }
                        Ok(!st)
                    })?;
                    if !equal && !defs.is_empty() {
                        defs.truncate(45);
                        cols.count = defs.len() as u16;
                        cols.cols = defs;
                    }
                }
                s.columns = cols;
                return Ok(true);
            }
            // §17.6.8 lnNumType; [MS-OI29500] 2.1.215: countBy within 1..=100, start
            // (numbers skipped, first number start + 1) within 0..=32767.
            b"lnNumType" => {
                s.line_numbers = Some(LineNumbering {
                    count_by: int(e, b"countBy").unwrap_or(1).clamp(1, 100) as u16,
                    start: int(e, b"start").unwrap_or(0).clamp(0, 32_767) as u32,
                    distance: twips(e, b"distance").filter(|t| t.0 >= 0),
                    restart: LineNumberRestart::parse(attr(e, b"restart").as_deref().unwrap_or("")),
                });
            }
            // §17.6.20 textDirection of the section
            b"textDirection" => {
                s.text_direction = attr(e, b"val")
                    .as_deref()
                    .and_then(TextDirection::parse)
                    .filter(|d| d.rotation() != 0);
            }
            b"titlePg" => s.title_page = on_off(e),
            // §17.11.16 noEndnote
            b"noEndnote" => s.layout.no_endnote = on_off(e),
            // §17.6.6 formProt
            b"formProt" => s.form_unprotected = !on_off(e),
            // §17.6.22 type
            b"type" => {
                s.break_type = match attr(e, b"val").as_deref() {
                    Some("continuous") => SectionBreak::Continuous,
                    Some("evenPage") => SectionBreak::EvenPage,
                    Some("oddPage") => SectionBreak::OddPage,
                    Some("nextColumn") => SectionBreak::NextColumn,
                    _ => SectionBreak::NextPage,
                };
            }
            // §17.6.12 pgNumType
            // §17.6.5 docGrid: kept when it has a grid type.
            b"docGrid" => {
                s.layout.doc_grid = attr(e, b"type")
                    .and_then(|t| bo_model::DocGridType::parse(&t))
                    .map(|kind| bo_model::DocGrid {
                        kind,
                        line_pitch: measure(int(e, b"linePitch").unwrap_or(360).max(0)),
                        char_space: int(e, b"charSpace")
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0),
                    });
            }
            b"pgNumType" => {
                s.page_number_start = int(e, b"start").map(|v| v.max(0) as u32);
                // @w:fmt (§17.18.59 ST_NumberFormat) of the page numbers.
                if let Some(f) = attr(e, b"fmt") {
                    s.layout.page_number_format = bo_model::PageNumberFormat::parse(&f);
                }
            }
            // §17.6.10 pgBorders
            b"pgBorders" => {
                let mut pb = PageBorders {
                    // §17.18.64 ST_PageBorderOffset (default text)
                    offset_from_page: attr(e, b"offsetFrom").as_deref() == Some("page"),
                    // §17.18.63 ST_PageBorderDisplay (default allPages)
                    display: PageBorderDisplay::parse(attr(e, b"display").as_deref().unwrap_or("")),
                    // §17.18.65 ST_PageBorderZOrder (default front)
                    behind: attr(e, b"zOrder").as_deref() == Some("back"),
                    ..PageBorders::default()
                };
                if st {
                    children(rr, |_, e, st, _| {
                        let flag = |a: &[u8]| attr(e, a).is_some_and(|v| on_off_value(&v));
                        // §17.6.21 top, §17.6.7 left, §17.6.2 bottom, §17.6.15 right
                        let edge = Some(PageBorder {
                            line: read_border(e),
                            shadow: flag(b"shadow"),
                            frame: flag(b"frame"),
                        });
                        match name(e) {
                            b"top" => pb.top = edge,
                            b"left" | b"start" => pb.left = edge,
                            b"bottom" => pb.bottom = edge,
                            b"right" | b"end" => pb.right = edge,
                            _ => {}
                        }
                        Ok(!st)
                    })?;
                }
                s.page_borders = Some(pb);
                return Ok(true);
            }
            // §17.13.5.32 sectPrChange
            b"sectPrChange" if st => {
                let info = rev_info(e);
                let mut old = None;
                children(rr, |rr, e, st, before| {
                    if st && name(e) == b"sectPr" {
                        old = Some(read_sect_pr(rr, ctx, media, before)?);
                        return Ok(true);
                    }
                    Ok(!st)
                })?;
                if let Some(o) = old {
                    s.change = Some(Box::new(o.change_snapshot(info)));
                }
                return Ok(true);
            }
            // §17.11.11 footnotePr / §17.11.4 endnotePr
            n @ (b"footnotePr" | b"endnotePr") if st => {
                let np = read_note_pr(rr)?;
                if n == b"footnotePr" {
                    s.footnote_pr = np;
                } else {
                    s.endnote_pr = np;
                }
                return Ok(true);
            }
            _ => {}
        }
        Ok(!st)
    })?;
    for (is_header, kind, id) in hf {
        let Some(target) = ctx.target(&id) else {
            continue;
        };
        let Some(part) = ctx.pkg.part(&target) else {
            continue;
        };
        let mut hctx = Ctx::new(ctx.pkg, &target)?;
        hctx.theme.clone_from(&ctx.theme);
        hctx.text = Arc::clone(&ctx.text);
        let blocks = read_header_part(&part.data, &hctx, media)?;
        s.hf_parts.0.push((is_header, kind.clone(), target.clone()));
        let set = if is_header {
            &mut s.headers
        } else {
            &mut s.footers
        };
        match kind.as_str() {
            "first" => set.first = Some(blocks),
            "even" => set.even = Some(blocks),
            _ => set.default = Some(blocks),
        }
    }
    s.src = Some(Raw::new(r.slice(before, r.pos()), s.props_fingerprint()));
    Ok(s)
}

/// Children of §17.11.11 footnotePr / §17.11.4 endnotePr in a section.
fn read_note_pr(r: &mut XmlReader<'_>) -> Result<NoteProps> {
    let mut np = NoteProps::default();
    children(r, |_, e, st, _| {
        let val = attr(e, b"val");
        match name(e) {
            // §17.11.21 / §17.11.22 pos
            b"pos" => np.pos = val.as_deref().and_then(NotePos::parse),
            // §17.11.17 numFmt
            b"numFmt" => np.fmt = val.as_deref().map(NumFormat::parse),
            // §17.11.20 numStart
            b"numStart" => np.start = int(e, b"val").map(|v| v.max(0) as u32),
            // §17.11.19 numRestart
            b"numRestart" => np.restart = val.as_deref().and_then(NoteRestart::parse),
            _ => {}
        }
        Ok(!st)
    })?;
    Ok(np)
}

/// §17.10.4 hdr / §17.10.2 ftr
fn read_header_part(
    data: &[u8],
    ctx: &Ctx<'_>,
    media: &mut BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Vec<Block>> {
    let mut r = XmlReader::new(data, &ctx.part);
    loop {
        match r.read()? {
            Event::Start(e) if matches!(name(&e), b"hdr" | b"ftr") => {
                return read_blocks(&mut r, ctx, media, &mut None);
            }
            Event::Eof => return Ok(Vec::new()),
            _ => {}
        }
    }
}

/// Exposed for the writer: all header/footer sets of a document as (is_header, kind, blocks).
pub(crate) fn header_footer_sets(s: &Section) -> Vec<(bool, &'static str, &Vec<Block>)> {
    fn push<'s>(v: &mut Vec<(bool, &'static str, &'s Vec<Block>)>, h: bool, set: &'s HeaderFooter) {
        if let Some(b) = &set.default {
            v.push((h, "default", b));
        }
        if let Some(b) = &set.first {
            v.push((h, "first", b));
        }
        if let Some(b) = &set.even {
            v.push((h, "even", b));
        }
    }
    let mut v = Vec::new();
    push(&mut v, true, &s.headers);
    push(&mut v, false, &s.footers);
    v
}
