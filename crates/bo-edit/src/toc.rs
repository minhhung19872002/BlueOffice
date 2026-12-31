//! Tables of contents (ECMA-376 Part 1, §17.16.5.68 TOC): the choices of the Table of Contents
//! dialog and gallery as field switches, their looks as paragraph styles `TOC1`…`TOC9`, the
//! content control a gallery table sits in (§17.5.2.12 docPartGallery "Table of Contents"), and
//! an update of the page numbers alone.

use crate::fields::{self, field_args, field_kind, Scope, TocRange};
use crate::ops::Op;
use crate::para::{self, Atom};
use crate::{max_control_id, para_clone, para_len, path_of, split_path};
use crate::{EditError, Pos, Result, Selection, Session};
use bo_model::index::body_paragraphs;
use bo_model::theme_color::ColorSpec;
use bo_model::{
    Alignment, Block, Border, Borders, ContentControl, ControlKind, Document, HalfPoints,
    ParaProps, Paragraph, RunContent, RunProps, Style, StyleKind, StyleSheet, TabLeader, Twips,
};
use serde::{Deserialize, Serialize};

/// §17.5.2.12 docPartGallery value of a table of contents.
pub const TOC_GALLERY: &str = "Table of Contents";
/// Style of the title above a table.
const TITLE_STYLE: &str = "TOCHeading";

/// A style and the level its paragraphs have in the table (`\t`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleLevel {
    /// Style name.
    pub style: String,
    /// Level 1 to 9.
    pub level: u8,
}

/// The choices of the Table of Contents dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TocSpec {
    /// Heading levels shown: 1 to this one.
    pub levels: u8,
    /// Built from the headings (`\o`).
    pub headings: bool,
    /// Built from other styles too (`\t`).
    pub styles: Vec<StyleLevel>,
    /// Built from the outline levels of the paragraphs (`\u`).
    pub outline: bool,
    /// Built from marked entries (`\f`, §17.16.5.66 TC fields).
    pub entries: bool,
    /// Page numbers are shown (else `\n`).
    pub page_numbers: bool,
    /// Page numbers stand at the right edge (else a space before them, `\p " "`).
    pub right_align: bool,
    /// Leader before right-aligned page numbers: `none`, `dot`, `hyphen`, `underscore`.
    pub leader: String,
    /// Entries link to their place (`\h`; `\z`: no page numbers in the web view).
    pub links: bool,
    /// Look put on the TOC styles ([`FORMATS`]); absent or `template`: they stay as they are.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

impl Default for TocSpec {
    fn default() -> Self {
        Self {
            levels: 3,
            headings: true,
            styles: Vec::new(),
            outline: true,
            entries: false,
            page_numbers: true,
            right_align: true,
            leader: "dot".into(),
            links: true,
            format: None,
        }
    }
}

/// Looks of a table of contents (BlueDoc's own), besides that of the template.
pub const FORMATS: [&str; 5] = ["clear", "ruled", "compact", "accent", "report"];

fn leader(name: &str) -> TabLeader {
    match name {
        "none" => TabLeader::None,
        "hyphen" => TabLeader::Hyphen,
        "underscore" => TabLeader::Underscore,
        _ => TabLeader::Dot,
    }
}

const fn leader_name(l: TabLeader) -> &'static str {
    match l {
        TabLeader::None => "none",
        TabLeader::Dot => "dot",
        TabLeader::Hyphen => "hyphen",
        TabLeader::Underscore => "underscore",
    }
}

impl TocSpec {
    /// The field instruction.
    #[must_use]
    pub fn instr(&self) -> String {
        let mut s = String::from("TOC");
        let levels = self.levels.clamp(1, 9);
        if self.headings {
            s.push_str(&format!(" \\o \"1-{levels}\""));
        }
        if !self.page_numbers {
            s.push_str(" \\n");
        } else if !self.right_align {
            s.push_str(" \\p \" \"");
        }
        if self.links {
            s.push_str(" \\h \\z");
        }
        if self.entries {
            s.push_str(" \\f");
        }
        // The list separates by commas: a name with one (or a quote) cannot be listed.
        let listed: Vec<String> = self
            .styles
            .iter()
            .filter(|s| !s.style.is_empty() && !s.style.contains([',', '"', '\\']))
            .map(|s| format!("{},{}", s.style, s.level.clamp(1, 9)))
            .collect();
        if !listed.is_empty() {
            s.push_str(&format!(" \\t \"{}\"", listed.join(",")));
        }
        if self.outline {
            s.push_str(" \\u");
        }
        s
    }

    /// The choices an instruction stands for; `lead` is the leader of its entries.
    fn of(instr: &str, lead: TabLeader) -> TocSpec {
        let args = field_args(instr);
        let has = |s: &str| args.iter().any(|a| a.eq_ignore_ascii_case(s));
        let value = |s: &str| {
            args.iter()
                .position(|a| a.eq_ignore_ascii_case(s))
                .and_then(|i| args.get(i + 1))
        };
        let list: Vec<&str> = value("\\t")
            .map(|l| l.split(',').collect())
            .unwrap_or_default();
        TocSpec {
            levels: if has("\\o") {
                fields::toc_levels(instr).1
            } else {
                3
            },
            headings: has("\\o"),
            styles: list
                .chunks(2)
                .filter_map(|c| {
                    Some(StyleLevel {
                        style: c.first()?.trim().to_owned(),
                        level: c.get(1)?.trim().parse::<u8>().ok()?.clamp(1, 9),
                    })
                })
                .collect(),
            outline: has("\\u"),
            entries: has("\\f"),
            page_numbers: !has("\\n"),
            right_align: !has("\\p"),
            leader: leader_name(lead).into(),
            links: has("\\h"),
            format: None,
        }
    }
}

/// A table of contents from the gallery or the dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TocInsert {
    /// The choices; the usual ones when absent.
    pub spec: TocSpec,
    /// Title above the table.
    pub title: Option<String>,
    /// In a content control of the gallery "Table of Contents" (a table of the gallery).
    pub control: bool,
    /// In place of the document's table of contents, when there is one.
    pub replace: bool,
    /// Entries to be typed by hand instead of a field: the text of each level.
    pub manual: Vec<String>,
}

/// What the dialogs need to know about the document's table of contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TocState {
    /// The document has one.
    pub exists: bool,
    /// The caret is in one.
    pub at_caret: bool,
    /// The choices of the one at the caret, else of the first.
    pub spec: TocSpec,
    /// Paragraph styles a table can be built from: name and heading level (absent: none).
    pub styles: Vec<TocStyle>,
}

/// A paragraph style of [`TocState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TocStyle {
    /// Style name.
    pub name: String,
    /// Its level when it is a heading (1 to 9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
}

/// Where a table of contents is: its section, its field (none in a table typed by hand), and the
/// blocks it takes up with its title and content control.
struct Found {
    section: usize,
    field: Option<TocRange>,
    first: usize,
    last: usize,
}

/// The control's properties are those of a table of contents of the gallery.
pub fn is_toc_control(cc: &ContentControl) -> bool {
    cc.block
        && cc
            .props_xml
            .as_deref()
            .is_some_and(|x| x.contains("docPartObj") && x.contains(TOC_GALLERY))
}

fn toc_control(id: i64) -> ContentControl {
    ContentControl {
        id: Some(id),
        alias: None,
        tag: None,
        kind: ControlKind::Other,
        lock: None,
        placeholder: false,
        block: true,
        // ECMA-376 Part 1, §17.5.2.38 sdtPr: id, then docPartObj (§17.5.2.11).
        props_xml: Some(format!(
            "<w:sdtPr><w:id w:val=\"{id}\"/><w:docPartObj><w:docPartGallery \
             w:val=\"{TOC_GALLERY}\"/><w:docPartUnique/></w:docPartObj></w:sdtPr>"
        )),
        data_binding: None,
        appearance: None,
        color: None,
        temporary: false,
    }
}

/// Style of the title: as the first heading, but not itself a heading (§17.7.4.9 name
/// "TOC Heading").
fn title_style(sheet: &StyleSheet) -> Style {
    let mut s = Style::new(TITLE_STYLE, "TOC Heading", StyleKind::Paragraph);
    let heading = sheet
        .styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("heading 1"));
    s.based_on = Some(heading.map_or_else(|| "Normal".into(), |h| h.id.clone()));
    s.next = Some("Normal".into());
    s.ui_priority = Some(39);
    // §17.3.1.20 outlineLvl 9: body text.
    s.ppr.outline_level = Some(9);
    // §17.9.18 numId 0: the title takes no number from numbered headings (measured).
    s.ppr.num = Some(bo_model::NumRef { num_id: 0, ilvl: 0 });
    if heading.is_none() {
        s.ppr.space_after = Some(Twips(120));
        s.rpr.bold = Some(true);
        s.rpr.size = Some(HalfPoints(32));
    }
    s
}

/// The style of level `n` with the look `format`.
fn format_level(s: &mut Style, format: &str, n: i32, accent: &ColorSpec) {
    let old = std::mem::take(&mut s.ppr);
    // What a look does not speak of stays: the tab stops.
    s.ppr = ParaProps {
        tabs: old.tabs,
        ..ParaProps::default()
    };
    s.rpr = RunProps {
        font: s.rpr.font.take(),
        ..RunProps::default()
    };
    s.src = None;
    let first = n == 1;
    let (p, r) = (&mut s.ppr, &mut s.rpr);
    let indent = |p: &mut ParaProps, step: i32| {
        if n > 1 {
            p.indent_left = Some(Twips(step * (n - 1)));
        }
    };
    match format {
        "clear" => {
            p.space_before = Some(Twips(if first { 160 } else { 0 }));
            p.space_after = Some(Twips(60));
            indent(p, 280);
            r.bold = first.then_some(true);
        }
        "ruled" => {
            p.space_before = Some(Twips(if first { 200 } else { 40 }));
            p.space_after = Some(Twips(40));
            indent(p, 200);
            r.bold = first.then_some(true);
            if first {
                p.borders = Some(Borders {
                    bottom: Some(Border {
                        color: Some(accent.color),
                        theme: accent.theme.clone(),
                        space: 1,
                        ..Border::single(4)
                    }),
                    ..Borders::default()
                });
            }
        }
        "compact" => {
            p.space_before = Some(Twips(0));
            p.space_after = Some(Twips(0));
            indent(p, 180);
            r.size = Some(HalfPoints(if first { 21 } else { 19 }));
        }
        "accent" => {
            p.space_before = Some(Twips(if first { 180 } else { 0 }));
            p.space_after = Some(Twips(40));
            indent(p, 240);
            if first {
                r.bold = Some(true);
                r.color = Some(accent.color);
                r.theme_color.clone_from(&accent.theme);
            }
        }
        // The hierarchy of a Vietnamese administrative report.
        _ => {
            p.space_before = Some(Twips(if first { 120 } else { 0 }));
            p.space_after = Some(Twips(60));
            p.align = Some(Alignment::Left);
            indent(p, 284);
            r.bold = (n <= 2).then_some(true);
            r.caps = first.then_some(true);
            r.italic = (n == 3).then_some(true);
        }
    }
}

/// The look `format` ([`FORMATS`]) on the styles of a table of figures, an index or a table of
/// authorities; `None` when nothing changes. Each style keeps its indents.
pub(crate) fn with_table_format(
    doc: &Document,
    kind: &str,
    format: Option<&str>,
) -> Option<StyleSheet> {
    let format = format.filter(|f| FORMATS.contains(f))?;
    let accent = crate::design::accent_color(doc, "accent1-BF");
    // Style and the level of a table of contents it looks like.
    let looks: Vec<(String, i32)> = match kind {
        "INDEX" => std::iter::once(("IndexHeading".to_owned(), 1))
            .chain((1..=9).map(|n| (format!("Index{n}"), n.min(8) + 1)))
            .collect(),
        "TOA" => vec![("TOAHeading".into(), 1), ("TableofAuthorities".into(), 2)],
        _ => vec![("TableofFigures".into(), 2)],
    };
    let ids: Vec<String> = looks.iter().map(|l| l.0.clone()).collect();
    let mut sheet = fields::ensure_styles(&doc.styles, &ids).unwrap_or_else(|| doc.styles.clone());
    for (id, level) in &looks {
        if let Some(s) = sheet.styles.iter_mut().find(|s| &s.id == id) {
            let (left, first) = (s.ppr.indent_left, s.ppr.indent_first_line);
            let keep = s.ppr.keep_next;
            format_level(s, format, *level, &accent);
            // The entries are not second to anything: only a heading stands out.
            if *level > 1 {
                (s.rpr.bold, s.rpr.italic) = (None, None);
            }
            (s.ppr.indent_left, s.ppr.indent_first_line) = (left, first);
            s.ppr.keep_next = keep;
        }
    }
    (sheet != doc.styles).then_some(sheet)
}

/// `sheet` with the look `format` on its TOC styles; `None` when nothing changes.
fn with_format(doc: &Document, format: Option<&str>) -> Option<StyleSheet> {
    let format = format.filter(|f| FORMATS.contains(f))?;
    // A darker variant of the first accent colour (w:themeShade BF: 25 % darker).
    let accent = crate::design::accent_color(doc, "accent1-BF");
    let ids: Vec<String> = (1..=9).map(|n| format!("TOC{n}")).collect();
    let mut sheet = fields::ensure_styles(&doc.styles, &ids).unwrap_or_else(|| doc.styles.clone());
    for (n, id) in (1..).zip(&ids) {
        if let Some(s) = sheet.styles.iter_mut().find(|s| &s.id == id) {
            format_level(s, format, n, &accent);
        }
    }
    (sheet != doc.styles).then_some(sheet)
}

impl Session {
    fn tocs(&self) -> Vec<Found> {
        let paths = body_paragraphs(&self.doc);
        let controls: Vec<(usize, usize, usize)> = self
            .block_spans()
            .into_iter()
            .filter(|s| is_toc_control(&s.cc))
            .filter_map(
                |s| match (&paths.get(s.first)?[..], &paths.get(s.last)?[..]) {
                    ([a, x], [b, y]) if a == b => Some((*a, *x, *y)),
                    _ => None,
                },
            )
            .collect();
        let mut out = Vec::new();
        for (section, s) in self.doc.sections.iter().enumerate() {
            for field in fields::toc_ranges(&s.blocks) {
                if field_kind(field.instr()) != "TOC" || crate::refs::is_figures(field.instr()) {
                    continue;
                }
                let around = controls
                    .iter()
                    .find(|c| c.0 == section && c.1 <= field.first && field.last <= c.2);
                let (first, last) = around.map_or((field.first, field.last), |c| (c.1, c.2));
                out.push(Found {
                    section,
                    field: Some(field),
                    first,
                    last,
                });
            }
        }
        // Tables of the gallery typed by hand.
        for (section, first, last) in controls {
            if !out.iter().any(|t| t.section == section && t.first == first) {
                out.push(Found {
                    section,
                    field: None,
                    first,
                    last,
                });
            }
        }
        out.sort_by_key(|t| (t.section, t.first));
        out
    }

    /// The table of contents at the caret, else the first one; and whether the caret is in it.
    fn toc_here(&self) -> Option<(Found, bool)> {
        let at = bo_model::index::para_path(&self.doc, self.selection.focus.para);
        let mut all = self.tocs();
        let here = all.iter().position(|t| {
            matches!(at.as_deref(), Some([s, b]) if *s == t.section && (t.first..=t.last).contains(b))
        });
        let i = here.unwrap_or(0);
        (i < all.len()).then(|| (all.swap_remove(i), here.is_some()))
    }

    /// The table of contents of the document for the dialogs.
    #[must_use]
    pub fn toc_state(&self) -> TocState {
        let found = self.toc_here();
        let spec = found
            .as_ref()
            .and_then(|(t, _)| {
                let field = t.field.as_ref()?;
                let lead = self.doc.sections[t.section]
                    .blocks
                    .get(field.first)
                    .and_then(Block::as_paragraph)
                    .map_or(TabLeader::Dot, crate::refs::leader_of);
                Some(TocSpec::of(field.instr(), lead))
            })
            .unwrap_or_default();
        let styles = self
            .doc
            .styles
            .styles
            .iter()
            .filter(|s| s.kind == StyleKind::Paragraph && !s.hidden && !s.id.starts_with("TOC"))
            .map(|s| TocStyle {
                level: s
                    .name
                    .to_ascii_lowercase()
                    .strip_prefix("heading ")
                    .and_then(|n| n.trim().parse().ok())
                    .filter(|n| (1..=9).contains(n)),
                name: s.name.clone(),
            })
            .collect();
        TocState {
            exists: found.is_some(),
            at_caret: found.is_some_and(|(_, here)| here),
            spec,
            styles,
        }
    }

    /// Insert a table of contents at the caret, or in place of the one there is, and fill it: one
    /// undo step. Returns how many fields changed.
    pub fn insert_toc_with(
        &mut self,
        toc: &TocInsert,
        pages_of: &mut dyn FnMut(&Document) -> Vec<u32>,
    ) -> Result<usize> {
        let old = toc.replace.then(|| self.toc_here()).flatten();
        let env = self.fields_now();
        let look = with_format(&self.doc, toc.spec.format.as_deref());
        let id = max_control_id(&self.doc) + 1;
        self.leave_floating_object();
        let mut n = 0;
        self.edit(|tx, sel| {
            if let Some(new) = look {
                tx.push(Op::Styles {
                    old: Box::new(tx.doc.styles.clone()),
                    new: Box::new(new),
                })?;
            }
            let (prefix, index, removed) = if let Some((t, _)) = &old {
                let gone = tx.doc.sections[t.section].blocks[t.first..=t.last].to_vec();
                (vec![t.section], t.first, gone)
            } else {
                let (a, b) = sel.ordered();
                let at = tx.delete_range(a, b)?;
                let path = path_of(tx.doc, &tx.paths(), at.para)?;
                if path.len() != 2 {
                    return Err(EditError::Unsupported(
                        "table of contents inside a table".into(),
                    ));
                }
                let len = para_len(&para_clone(tx.doc, &path)?);
                let (prefix, index) = split_path(&path);
                if at.offset > 0 && at.offset < len {
                    tx.split(at)?;
                }
                (prefix, index + usize::from(at.offset > 0), Vec::new())
            };
            let width = fields::text_width(tx.doc, prefix[0]);
            let mut paras = Vec::new();
            let mut need = Vec::new();
            if let Some(title) = toc.title.as_deref().filter(|t| !t.is_empty()) {
                if !tx.doc.styles.styles.iter().any(|s| s.id == TITLE_STYLE) {
                    let old = tx.doc.styles.clone();
                    let mut new = old.clone();
                    new.styles.push(title_style(&old));
                    tx.push(Op::Styles {
                        old: Box::new(old),
                        new: Box::new(new),
                    })?;
                }
                paras.push(styled(TITLE_STYLE, title));
            }
            if toc.manual.is_empty() {
                paras.push(fields::new_block_field_paragraph(
                    &toc.spec.instr(),
                    Some(leader(&toc.spec.leader)),
                    width,
                ));
            } else {
                for (n, text) in (1..=9).zip(&toc.manual) {
                    let style = format!("TOC{n}");
                    let mut p = styled(&style, text);
                    p.props.tabs = fields::new_block_field_paragraph(
                        "TOC",
                        Some(leader(&toc.spec.leader)),
                        width,
                    )
                    .props
                    .tabs;
                    need.push(style);
                    paras.push(p);
                }
            }
            if let Some(new) = fields::ensure_styles(&tx.doc.styles, &need) {
                tx.push(Op::Styles {
                    old: Box::new(tx.doc.styles.clone()),
                    new: Box::new(new),
                })?;
            }
            if toc.control {
                wrap(&mut paras, id);
            }
            tx.push(Op::Blocks {
                path: prefix.clone(),
                index,
                remove: removed,
                insert: paras.into_iter().map(Block::Paragraph).collect(),
            })?;
            n = tx.update_fields(pages_of, &env)?;
            let mut path = prefix;
            path.push(index);
            let para = tx.paths().iter().position(|p| *p == path).unwrap_or(0);
            Ok(Selection::caret(Pos::new(para, 0)))
        })?;
        self.fix_selection();
        Ok(n)
    }

    /// Remove the table of contents at the caret, else the first one, with its title and content
    /// control, in one undo step; `false` when there is none.
    pub fn remove_toc(&mut self) -> Result<bool> {
        let Some((t, _)) = self.toc_here() else {
            return Ok(false);
        };
        self.edit(|tx, _| {
            let blocks = &tx.doc.sections[t.section].blocks;
            let remove = blocks[t.first..=t.last].to_vec();
            // A section keeps at least one paragraph.
            let insert = if remove.len() == blocks.len() {
                vec![Block::Paragraph(Paragraph::default())]
            } else {
                Vec::new()
            };
            tx.push(Op::Blocks {
                path: vec![t.section],
                index: t.first,
                remove,
                insert,
            })?;
            let paths = tx.paths();
            let at = paths
                .iter()
                .position(|p| p.len() == 2 && p[0] == t.section && p[1] >= t.first)
                .unwrap_or(paths.len().saturating_sub(1));
            Ok(Selection::caret(Pos::new(at, 0)))
        })?;
        self.fix_selection();
        Ok(true)
    }

    /// Update the table of contents at the caret, else the first one: all of it, or (`pages`)
    /// only its page numbers, so that what was typed into it stays. One undo step; `None` when
    /// the document has none.
    pub fn update_toc(
        &mut self,
        pages: bool,
        pages_of: &mut dyn FnMut(&Document) -> Vec<u32>,
    ) -> Result<Option<usize>> {
        let Some((t, _)) = self.toc_here() else {
            return Ok(None);
        };
        let Some(at) = t.field.as_ref().map(|f| f.first) else {
            return Ok(Some(0));
        };
        let env = self.fields_now();
        let sel = self.selection;
        let mut n = 0;
        self.edit(|tx, _| {
            // The table grows and shrinks while it settles: its first block stays.
            n = tx.update_fields_with(pages_of, &|doc, on| {
                let Some(range) = fields::toc_ranges(&doc.sections[t.section].blocks)
                    .into_iter()
                    .find(|r| r.first == at)
                else {
                    return fields::update_in(doc, on, &env, Some(&Scope::default()));
                };
                let ranges = body_paragraphs(doc)
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.len() == 2
                            && p[0] == t.section
                            && (range.first..=range.last).contains(&p[1])
                    })
                    .map(|(pid, _)| (pid, 0, usize::MAX))
                    .collect();
                let scope = Scope { ranges };
                if pages {
                    fields::update_page_numbers(doc, on, &env, &scope)
                } else {
                    fields::update_in(doc, on, &env, Some(&scope))
                }
            })?;
            Ok(sel)
        })?;
        self.fix_selection();
        Ok(Some(n))
    }

    /// Mark a table of contents entry (§17.16.5.66 TC) after the selection: `text` (the selected
    /// text when absent) at `level` of the table `table` (a letter; `C`: the table of contents).
    pub fn mark_toc_entry(&mut self, text: &str, level: u8, table: char) -> Result<usize> {
        let text = text.trim();
        if text.is_empty() {
            return Err(EditError::Unsupported("entry without text".into()));
        }
        let quoted = text.replace('\\', "\\\\").replace('"', "\\\"");
        let table = if table.is_ascii_alphabetic() {
            table.to_ascii_uppercase()
        } else {
            'C'
        };
        let instr = format!("TC \"{quoted}\" \\f {table} \\l \"{}\"", level.clamp(1, 9));
        self.mark_with_fields(&instr, &[], &instr)
    }
}

fn styled(style: &str, text: &str) -> Paragraph {
    let props = ParaProps {
        style: Some(style.to_owned()),
        ..ParaProps::default()
    };
    Paragraph::new(
        props,
        para::rebuild(para::text_atoms(text, &RunProps::default())),
    )
}

/// Put `paras` in a content control of the gallery (§17.5.2.29 block-level sdt).
fn wrap(paras: &mut [Paragraph], id: i64) {
    let mark = |c: RunContent| -> Atom { (RunProps::default(), c) };
    if let Some(p) = paras.first_mut() {
        let mut atoms = para::flatten(p);
        atoms.insert(0, mark(RunContent::ControlStart(Box::new(toc_control(id)))));
        *p = para::with_atoms(p, atoms);
    }
    if let Some(p) = paras.last_mut() {
        let mut atoms = para::flatten(p);
        atoms.push(mark(RunContent::ControlEnd(true)));
        *p = para::with_atoms(p, atoms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_switches_and_back() {
        assert_eq!(TocSpec::default().instr(), r#"TOC \o "1-3" \h \z \u"#);
        let spec = TocSpec {
            levels: 2,
            styles: vec![StyleLevel {
                style: "Caption".into(),
                level: 3,
            }],
            outline: false,
            entries: true,
            right_align: false,
            leader: "hyphen".into(),
            ..TocSpec::default()
        };
        let instr = spec.instr();
        assert_eq!(instr, r#"TOC \o "1-2" \p " " \h \z \f \t "Caption,3""#);
        assert_eq!(TocSpec::of(&instr, TabLeader::Hyphen), spec);
        let bare = TocSpec {
            headings: false,
            page_numbers: false,
            links: false,
            ..TocSpec::default()
        };
        assert_eq!(bare.instr(), r"TOC \n \u");
        assert_eq!(TocSpec::of(&bare.instr(), TabLeader::Dot), bare);
    }

    #[test]
    fn every_look_differs_from_the_template() {
        let doc = Document::default();
        let mut seen: Vec<StyleSheet> = Vec::new();
        for f in FORMATS {
            let sheet = with_format(&doc, Some(f)).expect("a look");
            assert!(!seen.contains(&sheet), "{f}");
            seen.push(sheet);
        }
        assert!(with_format(&doc, Some("template")).is_none());
        assert!(with_format(&doc, None).is_none());
    }
}
