//! What copied content needs besides its blocks to look the same in another document: the styles
//! it uses with what they are based on, its lists, the defaults and theme of the document it
//! comes from, and the parts of its drawings (see [`crate::parts`]).
//!
//! A paste in the document the copy was made in finds the styles and lists there. In another
//! one, styles are matched by name: a style the document has keeps the document's definition,
//! others are added and look as they did; with "keep source formatting" the differences that are
//! left become direct formatting. Lists become lists of their own.
//!
//! The clipboard may hold anything, so parts and raw markup that a file could not hold are left
//! out.

use crate::blocks::{for_each_paragraph_mut, for_each_table_mut};
use crate::clip_sections::ClipSection;
use crate::parts::{retain_images, Bytes, Mover, Source};
use crate::{effective_para, effective_run, ClipBlocks, Op, Result, Session, Tx};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use bo_drawingml::dom;
use bo_model::slide::XmlElement;
use bo_model::{
    Block, Color, DocDesign, Document, NumRef, Numbering, ParaProps, Raw, RunContent, RunProps,
    Style, StyleKind, StyleSheet, ThemeFonts,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// See the module.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Parcel {
    /// Key of the document the content was copied from ([`Session::set_clip_key`]).
    doc: String,
    default_run: RunProps,
    default_para: ParaProps,
    styles: StyleSheet,
    numbering: Numbering,
    theme_fonts: ThemeFonts,
    theme_colors: Vec<(String, Color)>,
    color_map: Vec<(String, String)>,
    /// Parts by name, in base64.
    parts: BTreeMap<String, String>,
}

/// What a paste adds to the document besides its blocks.
#[derive(Default)]
pub(crate) struct Added {
    pub styles: Option<StyleSheet>,
    pub numbering: Option<Numbering>,
    pub media: BTreeMap<String, Bytes>,
}

impl Added {
    /// Puts it into the document.
    pub(crate) fn push(self, tx: &mut Tx<'_>) -> Result<()> {
        if let Some(new) = self.styles {
            tx.push(Op::Styles {
                old: Box::new(tx.doc.styles.clone()),
                new: Box::new(new),
            })?;
        }
        if let Some(new) = self.numbering {
            tx.push(Op::Numbering {
                old: Box::new(tx.doc.numbering.clone()),
                new: Box::new(new),
            })?;
        }
        for (name, bytes) in self.media {
            tx.push(Op::Media {
                old: tx.doc.media.get(&name).cloned(),
                name,
                new: Some(bytes),
            })?;
        }
        Ok(())
    }
}

/// Prefixes of the namespaces markup in a document uses (ECMA-376 Part 1, Annex A;
/// [MS-DOCX] §2.2, [MS-ODRAWXML] §2.2).
const PREFIXES: [(&str, &str); 26] = [
    (
        "r",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    ),
    (
        "m",
        "http://schemas.openxmlformats.org/officeDocument/2006/math",
    ),
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    (
        "pic",
        "http://schemas.openxmlformats.org/drawingml/2006/picture",
    ),
    (
        "wp",
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    ),
    (
        "c",
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
    ),
    (
        "mc",
        "http://schemas.openxmlformats.org/markup-compatibility/2006",
    ),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
    ("w10", "urn:schemas-microsoft-com:office:word"),
    (
        "w14",
        "http://schemas.microsoft.com/office/word/2010/wordml",
    ),
    (
        "w15",
        "http://schemas.microsoft.com/office/word/2012/wordml",
    ),
    (
        "w16",
        "http://schemas.microsoft.com/office/word/2018/wordml",
    ),
    (
        "w16cex",
        "http://schemas.microsoft.com/office/word/2018/wordml/cex",
    ),
    (
        "w16cid",
        "http://schemas.microsoft.com/office/word/2016/wordml/cid",
    ),
    (
        "w16du",
        "http://schemas.microsoft.com/office/word/2023/wordml/word16du",
    ),
    (
        "w16se",
        "http://schemas.microsoft.com/office/word/2015/wordml/symex",
    ),
    (
        "wp14",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing",
    ),
    (
        "wpc",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas",
    ),
    (
        "wpg",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup",
    ),
    (
        "wpi",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingInk",
    ),
    (
        "wps",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
    ),
    (
        "wne",
        "http://schemas.microsoft.com/office/word/2006/wordml",
    ),
    (
        "aink",
        "http://schemas.microsoft.com/office/drawing/2016/ink",
    ),
    (
        "am3d",
        "http://schemas.microsoft.com/office/drawing/2017/model3d",
    ),
    (
        "a14",
        "http://schemas.microsoft.com/office/drawing/2010/main",
    ),
];

/// Prefixes `el` uses that nothing in it declares; `w` is declared by every part of a document.
fn unbound<'e>(el: &'e XmlElement, known: &mut Vec<&'e str>, out: &mut BTreeSet<&'e str>) {
    let depth = known.len();
    known.extend(
        el.attrs
            .iter()
            .filter_map(|(k, _)| k.strip_prefix("xmlns:")),
    );
    let mut used = |p: &'e str| {
        if !matches!(p, "w" | "xml" | "xmlns") && !known.contains(&p) {
            out.insert(p);
        }
    };
    if let Some((p, _)) = el.name.split_once(':') {
        used(p);
    }
    for (k, v) in &el.attrs {
        if let Some((p, _)) = k.split_once(':') {
            used(p);
        }
        // Part 3, §10.2.1: the namespaces a choice requires.
        if k == "Requires" {
            v.split_whitespace().for_each(&mut used);
        }
    }
    for c in el.elements() {
        unbound(c, known, out);
    }
    known.truncate(depth);
}

/// Name of the element a fragment is read in.
const WRAP: &str = "bo-clip";

/// The root of a fragment of markup in an element of its own; `None` when it is not well formed.
fn fragment(xml: &str) -> Option<XmlElement> {
    if xml.contains(WRAP) {
        return None;
    }
    dom::parse(format!("<{WRAP}>{xml}</{WRAP}>").as_bytes(), "clip").ok()
}

/// Declares in `xml` the prefixes it takes from its document, named in `root` (the start tag of
/// the part) or known.
fn declare(raw: &mut Raw, root: &str) {
    let Some(el) = fragment(&raw.xml) else {
        return;
    };
    let mut open = BTreeSet::new();
    unbound(&el, &mut Vec::new(), &mut open);
    if open.is_empty() {
        return;
    }
    let ns = |p: &str| {
        let key = format!("xmlns:{p}=\"");
        let own = root.find(&key).and_then(|i| {
            let v = &root[i + key.len()..];
            v.find('"').map(|e| &v[..e])
        });
        own.or_else(|| PREFIXES.iter().find(|x| x.0 == p).map(|x| x.1))
    };
    let decl: String = open
        .iter()
        .filter_map(|p| Some(format!(" xmlns:{p}=\"{}\"", ns(p)?)))
        .collect();
    let start = raw.xml.find('<').unwrap_or(0);
    let name = raw.xml[start..].find([' ', '/', '>', '\t', '\r', '\n']);
    if let Some(i) = name.map(|i| start + i) {
        raw.xml = format!("{}{decl}{}", &raw.xml[..i], &raw.xml[i..]).into();
    }
}

/// Markup a document can hold: well formed, its prefixes declared and, coming from another
/// document (`other`), without relationships of that one.
fn sound(raw: &Raw, other: bool) -> bool {
    let Some(el) = fragment(&raw.xml) else {
        return false;
    };
    let mut open = BTreeSet::new();
    unbound(&el, &mut Vec::new(), &mut open);
    // Same document: what is not declared here is by the part, as it was.
    !other || open.is_empty() && !has_refs(&el)
}

fn has_refs(el: &XmlElement) -> bool {
    el.attrs.iter().any(|(k, _)| k.starts_with("r:")) || el.elements().any(has_refs)
}

/// Visit the raw markup in the content and properties of `blocks`; what `f` returns `false` for
/// goes.
fn retain_raw(blocks: &mut [Block], f: &mut dyn FnMut(&mut Raw) -> bool) {
    for_each_paragraph_mut(blocks, &mut |p| {
        p.props.unknown.retain_mut(&mut *f);
        if let Some(m) = &mut p.props.mark_run {
            m.unknown.retain_mut(&mut *f);
        }
        for r in &mut p.runs {
            r.props.unknown.retain_mut(&mut *f);
            r.content.retain_mut(|c| match c {
                RunContent::Opaque(r) | RunContent::Markup(r) => f(r),
                _ => true,
            });
        }
    });
    for_each_table_mut(blocks, &mut |t| {
        t.props.unknown.retain_mut(&mut *f);
        for r in &mut t.rows {
            r.props.unknown.retain_mut(&mut *f);
            for c in &mut r.cells {
                c.props.unknown.retain_mut(&mut *f);
            }
        }
    });
}

/// How many drawings and other objects `c` has.
fn objects(c: &mut ClipBlocks) -> usize {
    let mut n = 0;
    each_list(c, &mut |b| {
        for_each_paragraph_mut(b, &mut |p| {
            let all = p.runs.iter().flat_map(|r| &r.content);
            n += all
                .filter(|c| matches!(c, RunContent::Image(_) | RunContent::Opaque(_)))
                .count();
        });
    });
    n
}

/// Raw markup of a style or list level.
fn retain_raw_props(p: &mut ParaProps, r: &mut RunProps, f: &mut dyn FnMut(&mut Raw) -> bool) {
    p.unknown.retain_mut(&mut *f);
    r.unknown.retain_mut(&mut *f);
}

/// The ids of the styles `blocks` use.
fn used_styles(blocks: &mut [Block], out: &mut BTreeSet<String>) {
    for_each_paragraph_mut(blocks, &mut |p| {
        out.extend(p.props.style.clone());
        out.extend(p.props.mark_run.as_ref().and_then(|m| m.style.clone()));
        out.extend(p.runs.iter().filter_map(|r| r.props.style.clone()));
    });
    for_each_table_mut(blocks, &mut |t| out.extend(t.props.style.clone()));
}

/// `ids` and the styles they are based on, linked to and followed by.
fn closure(styles: &StyleSheet, ids: impl IntoIterator<Item = String>) -> Vec<&Style> {
    let mut open: Vec<String> = ids.into_iter().collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    while let Some(id) = open.pop() {
        let Some(s) = styles.styles.iter().find(|s| s.id == id) else {
            continue;
        };
        if seen.insert(id) {
            open.extend(
                [&s.based_on, &s.linked, &s.next]
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            out.push(s);
        }
    }
    out
}

/// Every list of blocks of `c`: the content and its notes.
pub(crate) fn each_list(c: &mut ClipBlocks, f: &mut dyn FnMut(&mut Vec<Block>)) {
    f(&mut c.blocks);
    for b in c.footnotes.values_mut().chain(c.endnotes.values_mut()) {
        f(b);
    }
    for x in &mut c.comments {
        f(&mut x.blocks);
    }
    for b in c.sections.iter_mut().flat_map(ClipSection::lists) {
        f(b);
    }
}

/// `direct` changed so that what was seen as `have` is seen as `want`; `unset` is the value that
/// stands for "not set" of a property.
fn patch<T: Serialize + DeserializeOwned>(
    direct: &mut T,
    want: &T,
    have: &T,
    unset: &dyn Fn(&str) -> Option<Value>,
) {
    let object = |v: &T| match serde_json::to_value(v) {
        Ok(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    let (want, have) = (object(want), object(have));
    let keys: BTreeSet<&String> = want.keys().chain(have.keys()).collect();
    let mut out = object(direct);
    let mut changed = false;
    for k in keys {
        let w = want.get(k).unwrap_or(&Value::Null);
        if w == have.get(k).unwrap_or(&Value::Null) {
            continue;
        }
        let v = if w.is_null() {
            unset(k)
        } else {
            Some(w.clone())
        };
        if let Some(v) = v {
            out.insert(k.clone(), v);
            changed = true;
        }
    }
    if changed {
        if let Ok(v) = serde_json::from_value(Value::Object(out)) {
            *direct = v;
        }
    }
}

/// Values for run properties that are not set (§17.3.2: a toggle is off, …).
fn unset_run(key: &str) -> Option<Value> {
    let default = |r: RunProps| serde_json::to_value(r).ok()?.get(key).cloned();
    match key {
        "bold" | "italic" | "strike" | "double_strike" | "caps" | "small_caps" | "hidden"
        | "outline" | "shadow" | "emboss" | "imprint" => Some(Value::Bool(false)),
        "underline" => default(RunProps {
            underline: Some(bo_model::Underline::None),
            ..RunProps::default()
        }),
        "vert_align" => default(RunProps {
            vert_align: Some(bo_model::VertAlign::Baseline),
            ..RunProps::default()
        }),
        "color" => default(RunProps {
            color: Some(Color { r: 0, g: 0, b: 0 }),
            ..RunProps::default()
        }),
        "size" => default(RunProps {
            size: Some(bo_model::HalfPoints(20)),
            ..RunProps::default()
        }),
        "spacing" | "kern" | "position" => Some(Value::from(0)),
        // The resolved font and colour stand in for these.
        "theme_ascii" | "theme_h_ansi" | "theme_east_asia" | "theme_cs" | "theme_color" => {
            Some(Value::Null)
        }
        _ => None,
    }
}

/// Values for paragraph properties that are not set (§17.3.1).
fn unset_para(key: &str) -> Option<Value> {
    let default = |p: ParaProps| serde_json::to_value(p).ok()?.get(key).cloned();
    match key {
        "indent_left" | "indent_right" | "indent_first_line" | "space_before" | "space_after" => {
            Some(Value::from(0))
        }
        "page_break_before"
        | "keep_next"
        | "keep_lines"
        | "contextual_spacing"
        | "bidi"
        | "suppress_line_numbers"
        | "suppress_auto_hyphens"
        | "mirror_indents" => Some(Value::Bool(false)),
        "widow_control" | "snap_to_grid" => Some(Value::Bool(true)),
        "align" => default(ParaProps {
            align: Some(bo_model::Alignment::Left),
            ..ParaProps::default()
        }),
        "line_spacing" => default(ParaProps {
            line_spacing: Some(bo_model::LineSpacing::default()),
            ..ParaProps::default()
        }),
        _ => None,
    }
}

/// `r` with the fonts and colour of the theme of `doc` by name and value.
pub(crate) fn resolved(doc: &Document, mut r: RunProps) -> RunProps {
    r.color = doc.run_color(&r);
    r.theme_color = None;
    for (theme, font) in [
        (&mut r.theme_ascii, &mut r.font),
        (&mut r.theme_h_ansi, &mut r.font_h_ansi),
        (&mut r.theme_east_asia, &mut r.font_east_asia),
        (&mut r.theme_cs, &mut r.font_cs),
    ] {
        if let Some(t) = theme.take() {
            if let Some(f) = doc.theme_fonts.resolve(&t) {
                *font = Some(f.to_owned());
            }
        }
    }
    r.style = None;
    // The language says nothing about the look.
    r.lang = None;
    r.unknown = Vec::new();
    r.without_revisions()
}

/// Paragraph properties to compare: the style and what belongs to the paragraph itself aside.
pub(crate) fn plain_para(mut p: ParaProps) -> ParaProps {
    p.style = None;
    p.num = None;
    p.mark_ins = None;
    p.mark_del = None;
    p.mark_run = None;
    p.change = None;
    p.unknown = Vec::new();
    p
}

/// Direct formatting that keeps the look of a paragraph and its runs in the other document.
struct Looks {
    para: ParaProps,
    runs: Vec<RunProps>,
}

impl Parcel {
    fn document(&self) -> Document {
        Document {
            default_run: self.default_run.clone(),
            default_para: self.default_para.clone(),
            styles: self.styles.clone(),
            numbering: self.numbering.clone(),
            theme_fonts: self.theme_fonts.clone(),
            design: DocDesign {
                theme_colors: self.theme_colors.clone(),
                color_map: self.color_map.clone(),
                ..DocDesign::default()
            },
            ..Document::default()
        }
    }
}

impl ClipBlocks {
    /// A document with what the parcel of `self` brings and nothing in it.
    pub(crate) fn document(&self) -> Option<Document> {
        let parcel = self.parcel.as_ref()?;
        let media = (parcel.parts.iter())
            .filter_map(|(n, b)| Some((n.clone(), Arc::new(STANDARD.decode(b).ok()?))))
            .collect();
        Some(Document {
            media,
            ..parcel.document()
        })
    }

    /// The notes go into `doc`.
    pub(crate) fn move_notes(&mut self, doc: &mut Document) {
        doc.footnotes = std::mem::take(&mut self.footnotes);
        doc.endnotes = std::mem::take(&mut self.endnotes);
    }
}

impl Session {
    /// The key of the document for its copies: content copied under another key comes from
    /// another document. Hosts set a random one.
    pub fn set_clip_key(&mut self, key: &str) {
        key.clone_into(&mut self.clip_key);
    }

    /// Was the content pasted since the last call copied in another document?
    pub fn take_pasted_other(&self) -> bool {
        self.pasted_other.take()
    }

    /// How many objects the content pasted since the last call lacks, because the parts they
    /// need did not come along.
    pub fn take_left_out(&self) -> usize {
        self.left_out.take()
    }

    /// This session edits a story (a header, a note, a text box) of the document of `main`.
    pub fn set_story_of(&mut self, main: &Session) {
        self.clip_key.clone_from(&main.clip_key);
        self.main_names = Some(main.bookmark_names());
        self.id_seed = main.id_seed;
        self.file = main.file.clone().or_else(|| main.doc.source.clone());
        self.doc
            .design
            .theme_colors
            .clone_from(&main.doc.design.theme_colors);
        self.doc
            .design
            .color_map
            .clone_from(&main.doc.design.color_map);
    }

    /// Take over what a paste in the story session with document `story` added besides blocks:
    /// the parts, styles and lists. One undo step with the story's change, see
    /// [`Session::end_story`].
    pub fn take_story(&mut self, story: &Document) -> Result<()> {
        let d = &self.doc;
        let added = Added {
            styles: (d.styles != story.styles).then(|| story.styles.clone()),
            numbering: (d.numbering != story.numbering).then(|| story.numbering.clone()),
            media: (story.media.iter())
                .filter(|(n, b)| d.media.get(*n) != Some(b))
                .map(|(n, b)| (n.clone(), b.clone()))
                .collect(),
        };
        if added.styles.is_none() && added.numbering.is_none() && added.media.is_empty() {
            return Ok(());
        }
        self.story_from.get_or_insert(self.undo.len());
        self.edit(|tx, sel| {
            added.push(tx)?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// The story session closed, its content put into the document as the last undo step
    /// (`changed`) or unchanged: what [`Session::take_story`] added joins it, or goes.
    pub fn end_story(&mut self, changed: bool) {
        let Some(from) = self.story_from.take() else {
            return;
        };
        if changed {
            self.merge_history_since(from);
            return;
        }
        while self.undo.len() > from {
            self.undo();
        }
        self.redo.clear();
    }

    /// The content of `page`, a document that is no file: its styles are the built-in ones where
    /// there are any, and what it does not say is as in this document.
    pub(crate) fn clip_of_page(&self, page: &Document) -> ClipBlocks {
        let mut styles = page.styles.clone();
        for s in &mut styles.styles {
            if let Some(b) = crate::builtin_style(&s.id) {
                *s = b;
            }
        }
        let mut clip = ClipBlocks {
            blocks: (page.sections.iter())
                .flat_map(|s| s.blocks.iter().cloned())
                .collect(),
            footnotes: page.footnotes.clone(),
            endnotes: page.endnotes.clone(),
            comments: page.comments.clone(),
            parcel: Some(Box::new(Parcel {
                doc: "page".into(),
                default_run: self.doc.default_run.clone(),
                default_para: self.doc.default_para.clone(),
                styles,
                numbering: page.numbering.clone(),
                theme_fonts: self.doc.theme_fonts.clone(),
                theme_colors: self.doc.design.theme_colors.clone(),
                color_map: self.doc.design.color_map.clone(),
                parts: (page.media.iter())
                    .map(|(n, b)| (n.clone(), STANDARD.encode(b.as_slice())))
                    .collect(),
            })),
            ..ClipBlocks::default()
        };
        // Equations: markup without its prefixes is not taken.
        each_list(&mut clip, &mut |b| {
            retain_raw(b, &mut |r| {
                declare(r, "");
                true
            });
        });
        clip
    }

    /// Pack what the content of `c` needs in another document.
    pub(crate) fn pack(&self, c: &mut ClipBlocks) {
        if self.copies_stay {
            c.parcel = Some(Box::new(Parcel {
                doc: self.clip_key.clone(),
                ..Parcel::default()
            }));
            return;
        }
        let file = self.file.as_deref().or(self.doc.source.as_deref());
        // Raw markup declares its own prefixes.
        let root = file.map_or("", |f| f.body_prefix.as_str());
        each_list(c, &mut |b| {
            retain_raw(b, &mut |r| {
                declare(r, root);
                true
            });
        });
        // Parts under names of the clipboard's own.
        let source = Source::new(&self.doc, file);
        let mut m = Mover {
            bytes: &|n| source.bytes(n),
            rels: &|n| source.rels(n),
            diagram: &|i| source.diagram(i),
            taken: &|_| false,
            same: &|_, _| None,
            start: 1,
            strict: false,
            out: BTreeMap::new(),
            files: BTreeMap::new(),
            next: BTreeMap::new(),
        };
        each_list(c, &mut |b| {
            retain_images(b, &mut |i| {
                m.image(i);
                true
            });
        });
        // Styles and lists in use.
        let mut ids = BTreeSet::new();
        let mut nums = BTreeSet::new();
        each_list(c, &mut |b| {
            used_styles(b, &mut ids);
            for_each_paragraph_mut(b, &mut |p| nums.extend(p.props.num.map(|n| n.num_id)));
        });
        let d = &self.doc;
        // The default ones say how text without a style looks.
        for k in [StyleKind::Paragraph, StyleKind::Character] {
            ids.extend(d.styles.default_of(k).map(|s| s.id.clone()));
        }
        let mut styles: Vec<Style> = closure(&d.styles, ids).into_iter().cloned().collect();
        nums.extend(styles.iter().filter_map(|s| s.ppr.num.map(|n| n.num_id)));
        for s in &mut styles {
            s.src = None;
            let mut keep = |r: &mut Raw| {
                declare(r, root);
                true
            };
            retain_raw_props(&mut s.ppr, &mut s.rpr, &mut keep);
            s.extra.retain_mut(&mut keep);
        }
        let nums: Vec<_> = (d.numbering.nums.iter())
            .filter(|n| nums.contains(&n.id))
            .cloned()
            .collect();
        let mut abstracts: Vec<_> = (d.numbering.abstracts.iter())
            .filter(|a| nums.iter().any(|n| n.abstract_id == a.id))
            .cloned()
            .collect();
        m.bullets(&mut abstracts);
        let parts = std::mem::take(&mut m.out);
        c.parcel = Some(Box::new(Parcel {
            doc: self.clip_key.clone(),
            default_run: d.default_run.clone(),
            default_para: d.default_para.clone(),
            styles: StyleSheet {
                styles,
                latent: None,
            },
            numbering: Numbering {
                abstracts,
                nums,
                style_links: Vec::new(),
            },
            theme_fonts: d.theme_fonts.clone(),
            theme_colors: d.design.theme_colors.clone(),
            color_map: d.design.color_map.clone(),
            parts: (parts.into_iter())
                .map(|(n, b)| (n, STANDARD.encode(b.as_slice())))
                .collect(),
        }));
    }

    /// Make the content of `c` ready for this document. `keep`: text from another document looks
    /// as it did there, also in styles both documents have.
    pub(crate) fn unpack(&self, c: &mut ClipBlocks, keep: bool) -> Added {
        let mut parcel = c.parcel.take().map(|p| *p).unwrap_or_default();
        let other = parcel.doc != self.clip_key;
        self.pasted_other.set(other);
        if !other {
            c.sections.iter_mut().for_each(ClipSection::keep_parts);
        }
        let had = objects(c);
        each_list(c, &mut |b| retain_raw(b, &mut |r| sound(r, other)));
        let mut added = Added {
            media: self.take_parts(c, &mut parcel, other),
            ..Added::default()
        };
        self.left_out.set(had.saturating_sub(objects(c)));
        let from = parcel.document();
        let mut looks = Vec::new();
        if other && keep {
            let mut seen = HashMap::new();
            each_list(c, &mut |b| {
                for_each_paragraph_mut(b, &mut |p| {
                    let para = plain_para(effective_para(&from, &p.props));
                    let runs = (p.runs.iter())
                        .map(|r| {
                            let key = (p.props.style.clone(), r.props.clone());
                            let make = || resolved(&from, effective_run(&from, p, &r.props));
                            seen.entry(key).or_insert_with(make).clone()
                        })
                        .collect();
                    looks.push(Looks { para, runs });
                });
            });
        }
        let to = self.take_styles(c, &from, other);
        if other && keep {
            let mut looks = looks.into_iter();
            let mut seen: HashMap<(Option<String>, RunProps, RunProps), RunProps> = HashMap::new();
            each_list(c, &mut |b| {
                for_each_paragraph_mut(b, &mut |p| {
                    let Some(l) = looks.next() else { return };
                    let have = plain_para(effective_para(&to, &p.props));
                    let style = p.props.style.clone();
                    let new: Vec<RunProps> = (p.runs.iter().zip(l.runs))
                        .map(|(r, want)| {
                            let key = (style.clone(), r.props.clone(), want);
                            if let Some(done) = seen.get(&key) {
                                return done.clone();
                            }
                            let have = resolved(&to, effective_run(&to, p, &r.props));
                            let mut direct = r.props.clone();
                            patch(&mut direct, &key.2, &have, &unset_run);
                            seen.insert(key, direct.clone());
                            direct
                        })
                        .collect();
                    for (r, n) in p.runs.iter_mut().zip(new) {
                        r.props = n;
                    }
                    patch(&mut p.props, &l.para, &have, &unset_para);
                });
            });
        }
        if to.styles != self.doc.styles {
            added.styles = Some(to.styles);
        }
        if to.numbering != self.doc.numbering {
            added.numbering = Some(to.numbering);
        }
        added
    }

    /// The drawings of `c` get parts of their own in this document; one whose parts did not come
    /// along goes.
    fn take_parts(
        &self,
        c: &mut ClipBlocks,
        parcel: &mut Parcel,
        other: bool,
    ) -> BTreeMap<String, Bytes> {
        let parts: BTreeMap<&str, Bytes> = (parcel.parts.iter())
            .filter_map(|(n, b)| Some((n.as_str(), Arc::new(STANDARD.decode(b).ok()?))))
            .collect();
        let as_media = Document {
            media: (parts.iter())
                .map(|(n, b)| ((*n).to_owned(), b.clone()))
                .collect(),
            ..Document::default()
        };
        // A copy within the document may leave its parts where they are.
        if !other && parts.is_empty() {
            for l in parcel
                .numbering
                .abstracts
                .iter_mut()
                .flat_map(|a| &mut a.levels)
            {
                l.picture = None;
            }
            return BTreeMap::new();
        }
        let packed = Source::new(&as_media, None);
        // Names in use: also those only the file has, when it is not all in the media.
        let file = Source::new(
            &self.doc,
            self.file.as_deref().or(self.doc.source.as_deref()),
        );
        let mut taken: BTreeSet<String> = self
            .doc
            .media
            .keys()
            .map(|k| k.to_ascii_lowercase())
            .collect();
        if !parts.is_empty() {
            let names = file.pkg().map(bo_opc::Package::parts).unwrap_or_default();
            taken.extend(names.iter().map(|p| p.name.to_ascii_lowercase()));
        }
        let mut m = Mover {
            bytes: &|n| parts.get(n).cloned(),
            rels: &|n| packed.rels(n),
            diagram: &|i| packed.diagram(i),
            taken: &|n| taken.contains(&n.to_ascii_lowercase()),
            same: &|b, e| {
                (self.doc.media.iter())
                    .find(|(n, x)| {
                        x.len() == b.len()
                            && n.contains("/media/")
                            && n.to_ascii_lowercase().ends_with(e)
                            && x == &b
                    })
                    .map(|(n, _)| n.clone())
            },
            start: self.part_number_start(1),
            strict: true,
            out: BTreeMap::new(),
            files: BTreeMap::new(),
            next: BTreeMap::new(),
        };
        each_list(c, &mut |b| {
            retain_images(b, &mut |i| m.image(i));
        });
        m.bullets(&mut parcel.numbering.abstracts);
        std::mem::take(&mut m.out)
    }

    /// The styles and lists of `c` as this document has them; returns its definitions with those
    /// that were missing.
    fn take_styles(&self, c: &mut ClipBlocks, from: &Document, other: bool) -> Document {
        let mut to = Document {
            styles: self.doc.styles.clone(),
            numbering: self.doc.numbering.clone(),
            default_run: self.doc.default_run.clone(),
            default_para: self.doc.default_para.clone(),
            theme_fonts: self.doc.theme_fonts.clone(),
            design: DocDesign {
                theme_colors: self.doc.design.theme_colors.clone(),
                color_map: self.doc.design.color_map.clone(),
                ..DocDesign::default()
            },
            ..Document::default()
        };
        let mut used = BTreeSet::new();
        each_list(c, &mut |b| used_styles(b, &mut used));
        // Styles by name: the ids differ between languages.
        let mut ids: BTreeMap<String, String> = BTreeMap::new();
        let mut missing: Vec<&Style> = Vec::new();
        for s in closure(&from.styles, used) {
            let here = (to.styles.styles.iter())
                .find(|t| !other && t.id == s.id)
                .or_else(|| {
                    (to.styles.styles.iter())
                        .find(|t| t.kind == s.kind && t.name.eq_ignore_ascii_case(&s.name))
                });
            if let Some(t) = here {
                ids.insert(s.id.clone(), t.id.clone());
                continue;
            }
            let free = |id: &String| to.style(id).is_none() && !ids.values().any(|v| v == id);
            let mut id = s.id.clone();
            let mut n = 0u32;
            while !free(&id) {
                n += 1;
                id = format!("{}{n}", s.id);
            }
            ids.insert(s.id.clone(), id);
            missing.push(s);
        }
        let name = |id: &Option<String>| id.as_ref().and_then(|i| ids.get(i)).cloned();
        // Lists (§17.9.15 num): of their own, one for each used.
        let mut nums: BTreeMap<i32, Option<i32>> = BTreeMap::new();
        let known = |n: i32| !other && self.doc.numbering.nums.iter().any(|x| x.id == n);
        let mut list = |to: &mut Document, n: NumRef| {
            if n.num_id == 0 || known(n.num_id) {
                return Some(n);
            }
            let id = *nums.entry(n.num_id).or_insert_with(|| {
                let id = crate::styles::copy_num(from, to, n.num_id)?;
                if let Some(a) = to.numbering.abstracts.last_mut() {
                    for l in &mut a.levels {
                        // §17.9.23 pStyle: the style of a level, when it came along.
                        l.pstyle = (l.pstyle.as_ref())
                            .filter(|p| missing.iter().any(|s| s.id == **p))
                            .and_then(|p| ids.get(p).cloned());
                        l.ppr.style = None;
                        let mut ok = |r: &mut Raw| sound(r, true);
                        retain_raw_props(&mut l.ppr, &mut l.rpr, &mut ok);
                    }
                }
                Some(id)
            });
            id.map(|num_id| NumRef { num_id, ..n })
        };
        for s in &missing {
            let mut new = (*s).clone();
            new.id = name(&Some(s.id.clone())).unwrap_or_default();
            new.based_on = name(&s.based_on);
            new.next = name(&s.next);
            new.linked = name(&s.linked);
            new.src = None;
            new.is_default = false;
            new.ppr.num = s.ppr.num.and_then(|n| list(&mut to, n));
            let mut ok = |r: &mut Raw| sound(r, true);
            retain_raw_props(&mut new.ppr, &mut new.rpr, &mut ok);
            new.extra.retain_mut(&mut ok);
            to.styles.styles.push(new);
        }
        if other {
            keep_looks(&missing, &ids, from, &mut to);
        }
        each_list(c, &mut |b| {
            for_each_paragraph_mut(b, &mut |p| {
                p.props.style = name(&p.props.style);
                if let Some(m) = &mut p.props.mark_run {
                    m.style = name(&m.style);
                }
                for r in &mut p.runs {
                    r.props.style = name(&r.props.style);
                }
                p.props.num = p.props.num.and_then(|n| list(&mut to, n));
            });
            for_each_table_mut(b, &mut |t| t.props.style = name(&t.props.style));
        });
        to
    }
}

/// Styles that were added look as in the document they come from, whose defaults and base styles
/// may differ: the base of a style first, so that what follows from it is not repeated.
fn keep_looks(
    missing: &[&Style],
    ids: &BTreeMap<String, String>,
    from: &Document,
    to: &mut Document,
) {
    let mut order: Vec<&Style> = (missing.iter().copied())
        .filter(|s| matches!(s.kind, StyleKind::Paragraph | StyleKind::Character))
        .collect();
    order.sort_by_key(|s| from.styles.chain(&s.id).len());
    for s in order {
        let Some(id) = ids.get(&s.id) else { continue };
        let look = |d: &Document, id: &str| {
            if s.kind == StyleKind::Character {
                let r = d.styles.resolve_character(id);
                (ParaProps::default(), resolved(d, r))
            } else {
                let (p, r) = d.styles.resolve_paragraph(id);
                (
                    plain_para(p.inherit(&d.default_para)),
                    resolved(d, r.inherit(&d.default_run)),
                )
            }
        };
        let (want, have) = (look(from, &s.id), look(to, id));
        if let Some(t) = to.styles.styles.iter_mut().find(|t| t.id == *id) {
            patch(&mut t.ppr, &want.0, &have.0, &unset_para);
            patch(&mut t.rpr, &want.1, &have.1, &unset_run);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "parcel_tests.rs"]
mod tests;
