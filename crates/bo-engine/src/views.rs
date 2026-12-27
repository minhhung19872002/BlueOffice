//! BlueDoc views: print / web / draft layouts, formatting marks, the document
//! outline (outline view and navigation pane) and find results with context.
//!
//! Web and draft layouts lay out a *view copy* of the document: the same blocks
//! (so paragraph ids, carets and edits are unchanged) in sections whose page
//! setup is adjusted — web: the page is as wide as the window and has no
//! headers, footers, page borders or columns; draft: the print page size without
//! headers, footers, page borders or columns. Saving and the model are not affected.

use crate::edit::{Command, EditResult};
use crate::{Engine, Result};
use bo_edit::outline::OutlineEntry;
use bo_edit::Match;
use bo_layout::{Line, LineSource};
use bo_model::index::{blocks_at, body_paragraphs, para_at, para_index, OBJECT};
use bo_model::{Columns, Document, HeaderFooter, RunContent, SectionBreak, Twips};
use serde::{Deserialize, Serialize};

/// Layout used by the BlueDoc view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewMode {
    /// Pages as printed.
    #[default]
    Print,
    /// Text reflows to the window width; no page decorations.
    Web,
    /// Print page width, no headers/footers or page decorations.
    Draft,
    /// View › Immersive Reader (BlueDoc round 17): the web layout with a column of the
    /// chosen width centred in the window, optional wide text spacing and page colour.
    Immersive,
    /// Read Mode in columns (DOC-VIEW-001): text flows into screens of `width` × `height`
    /// points, one per column.
    Read,
}

/// Immersive Reader settings of the view (none of them changes the document).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Immersive {
    /// Width of the text column in points (0: the whole window).
    pub column: f32,
    /// Text Spacing: wider letters, words and lines.
    pub spacing: bool,
    /// Page Color: 0 none, 1 sepia, 2 inverse (white text on black).
    pub color: u8,
}

/// The view layout and, for the web layout, the window width.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ViewLayout {
    /// Layout.
    pub mode: ViewMode,
    /// Width of the web layout page in points.
    pub width: f32,
    /// Height of a Read Mode column in points.
    pub height: f32,
    /// Immersive Reader settings (with [`ViewMode::Immersive`]).
    pub immersive: Immersive,
}

/// Narrowest and widest web layout page (points).
const WEB_WIDTH: (f32, f32) = (144.0, 4000.0);
/// Side margins of the web layout (points).
const WEB_SIDE: f32 = 24.0;
/// Top/bottom margins of the web layout (points).
const WEB_TOP: f32 = 12.0;
/// Height of one web layout strip (points): the view stacks strips without gaps.
const WEB_HEIGHT: f32 = 1440.0;

fn twips(pt: f32) -> Twips {
    Twips((pt * 20.0).round() as i32)
}

/// The view copy laid out for `view` (`None`: the print layout lays out `doc` itself).
pub fn view_document(doc: &Document, view: ViewLayout) -> Option<Document> {
    if view.mode == ViewMode::Print {
        return None;
    }
    let mut d = doc.clone();
    let width = view.width.clamp(WEB_WIDTH.0, WEB_WIDTH.1);
    for (i, s) in d.sections.iter_mut().enumerate() {
        // ECMA-376 Part 1, §17.10 headers/footers and §17.6.10 pgBorders are print decorations.
        s.headers = HeaderFooter::default();
        s.footers = HeaderFooter::default();
        s.title_page = false;
        s.page_borders = None;
        // §17.6.4 cols: one column.
        s.columns = Columns::default();
        if matches!(view.mode, ViewMode::Web | ViewMode::Immersive) {
            let p = &mut s.page;
            p.width = twips(width);
            p.height = twips(WEB_HEIGHT);
            p.margin_left = twips(WEB_SIDE.min(width / 8.0));
            let col = view.immersive.column;
            if view.mode == ViewMode::Immersive && col > 0.0 && col < width - 2.0 * WEB_SIDE {
                p.margin_left = twips((width - col) / 2.0);
            }
            p.margin_right = p.margin_left;
            p.margin_top = twips(WEB_TOP);
            p.margin_bottom = twips(WEB_TOP);
            p.header = Twips(0);
            p.footer = Twips(0);
            // §17.6.22 type: sections follow each other without new pages.
            if i > 0 {
                s.break_type = SectionBreak::Continuous;
            }
        }
    }
    if view.mode == ViewMode::Read {
        read_copy(
            &mut d,
            width,
            view.height.clamp(READ_HEIGHT.0, READ_HEIGHT.1),
        );
    }
    if view.mode == ViewMode::Immersive {
        immersive_copy(&mut d, view.immersive);
    }
    Some(d)
}

/// Shortest and tallest Read Mode column (points).
const READ_HEIGHT: (f32, f32) = (144.0, 4000.0);
/// Margins of a Read Mode column (points).
const READ_MARGIN: f32 = 18.0;

/// Read Mode columns of the view copy: every page is one column, sections follow each other,
/// pictures wider or taller than the column shrink to it.
fn read_copy(d: &mut Document, width: f32, height: f32) {
    fn walk(blocks: &mut [bo_model::Block], (w, h): (f32, f32)) {
        for b in blocks {
            match b {
                bo_model::Block::Paragraph(p) => {
                    for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
                        let RunContent::Image(img) = c else { continue };
                        // §20.4.2.8 inline: only pictures in the line of text.
                        let (iw, ih) = (img.width.to_pt(), img.height.to_pt());
                        let k = (w / iw).min(h / ih);
                        if img.anchor.is_none() && k.is_finite() && k < 1.0 {
                            img.width = bo_model::Emu((img.width.0 as f64 * f64::from(k)) as i64);
                            img.height = bo_model::Emu((img.height.0 as f64 * f64::from(k)) as i64);
                        }
                    }
                }
                bo_model::Block::Table(t) => {
                    for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                        walk(&mut c.blocks, (w, h));
                    }
                }
                bo_model::Block::Opaque(_) => {}
            }
        }
    }
    let room = (width - 2.0 * READ_MARGIN, height - 2.0 * READ_MARGIN - 24.0);
    for (i, s) in d.sections.iter_mut().enumerate() {
        let p = &mut s.page;
        p.width = twips(width);
        p.height = twips(height);
        let m = twips(READ_MARGIN);
        (p.margin_left, p.margin_right, p.margin_top, p.margin_bottom) = (m, m, m, m);
        p.header = Twips(0);
        p.footer = Twips(0);
        // §17.6.22 type: a section break is no new column.
        if i > 0 {
            s.break_type = SectionBreak::Continuous;
        }
        walk(&mut s.blocks, room);
    }
}

/// Text Spacing and Page Color of the Immersive Reader on the view copy: every paragraph
/// gets 2.125 lines (§17.3.1.33 spacing) and every run 4 pt more character spacing
/// (§17.3.2.35 spacing); sepia or black page (§17.2.1 background), white text on black.
fn immersive_copy(d: &mut Document, im: Immersive) {
    fn walk(blocks: &mut [bo_model::Block], f: &dyn Fn(&mut bo_model::Paragraph)) {
        for b in blocks {
            match b {
                bo_model::Block::Paragraph(p) => f(p),
                bo_model::Block::Table(t) => {
                    for row in &mut t.rows {
                        for cell in &mut row.cells {
                            walk(&mut cell.blocks, f);
                        }
                    }
                }
                bo_model::Block::Opaque(_) => {}
            }
        }
    }
    let inverse = im.color == 2;
    let edit = |p: &mut bo_model::Paragraph| {
        if im.spacing {
            p.props.line_spacing = Some(bo_model::LineSpacing::Auto(510));
        }
        for r in &mut p.runs {
            if im.spacing {
                r.props.spacing = Some(Twips(80));
            }
            if inverse {
                r.props.color = bo_model::Color::from_hex("FFFFFF");
            }
        }
    };
    for s in &mut d.sections {
        walk(&mut s.blocks, &edit);
    }
    let bg = match im.color {
        1 => bo_model::Color::from_hex("F4ECD8"),
        2 => bo_model::Color::from_hex("000000"),
        _ => None,
    };
    if bg.is_some() {
        d.design.background = bg;
        d.design.display_background_shape = true;
    }
}

/// Kind of a formatting mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FormatMarkKind {
    /// End of a paragraph (¶).
    Paragraph,
    /// Space (·).
    Space,
    /// No-break space (°).
    NoBreakSpace,
    /// Tab (→).
    Tab,
    /// Line break (↵, §17.3.3.1 br).
    LineBreak,
    /// Page break (§17.3.3.1 br type="page").
    PageBreak,
    /// Column break.
    ColumnBreak,
    /// Anchor of a floating object (§20.4.2.3 anchor).
    Anchor,
    /// End of a table cell (¤ in place of ¶ after the cell's last paragraph,
    /// §17.4.66 tc).
    CellEnd,
    /// End of a table row (¤ right of the row, §17.4.79 tr).
    RowEnd,
    /// Optional hyphen (¬, §17.3.3.29 softHyphen).
    OptionalHyphen,
}

/// Kinds of formatting marks shown one by one (File › Options › Display: Tab characters,
/// Spaces, Paragraph marks, Hidden text, Optional hyphens, Object anchors). Line, page and
/// column breaks and the cell / row ends go with the paragraph marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MarkKinds {
    /// Tab characters (→).
    pub tabs: bool,
    /// Spaces (·, ° for no-break spaces).
    pub spaces: bool,
    /// Paragraph marks (¶) with breaks and table cell / row ends.
    pub paragraphs: bool,
    /// Hidden text (§17.3.2.41 vanish) is shown.
    pub hidden: bool,
    /// Optional hyphens (¬).
    pub optional_hyphens: bool,
    /// Object anchors.
    pub anchors: bool,
}

impl MarkKinds {
    /// Every kind (the ¶ button).
    pub fn all() -> Self {
        MarkKinds {
            tabs: true,
            spaces: true,
            paragraphs: true,
            hidden: true,
            optional_hyphens: true,
            anchors: true,
        }
    }

    /// Some kind of mark is shown.
    pub fn any(&self) -> bool {
        self.tabs
            || self.spaces
            || self.paragraphs
            || self.hidden
            || self.optional_hyphens
            || self.anchors
    }

    /// Marks of `kind` are shown.
    pub fn shows(&self, kind: FormatMarkKind) -> bool {
        use FormatMarkKind as K;
        match kind {
            K::Tab => self.tabs,
            K::Space | K::NoBreakSpace => self.spaces,
            K::Anchor => self.anchors,
            K::OptionalHyphen => self.optional_hyphens,
            K::Paragraph
            | K::LineBreak
            | K::PageBreak
            | K::ColumnBreak
            | K::CellEnd
            | K::RowEnd => self.paragraphs,
        }
    }
}

/// A formatting mark on a page (points), drawn by the view only (never printed).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatMark {
    /// What the mark shows.
    pub kind: FormatMarkKind,
    /// Left edge.
    pub x: f32,
    /// Width of the marked character (0 for the paragraph mark).
    pub w: f32,
    /// Top of the line.
    pub top: f32,
    /// Height of the line.
    pub h: f32,
    /// Baseline.
    pub baseline: f32,
    /// Font size of the line's text (points).
    pub size: f32,
}

/// An outline entry with the page where the paragraph starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    /// The entry.
    #[serde(flatten)]
    pub entry: OutlineEntry,
    /// 0-based page index (of the current layout).
    pub page: usize,
}

/// A find match with its context (navigation pane results).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindResult {
    /// The match (select it with `selectMatch`).
    #[serde(rename = "match")]
    pub m: Match,
    /// Text before the match.
    pub before: String,
    /// The matched text (its first paragraph).
    pub text: String,
    /// Text after the match.
    pub after: String,
    /// 0-based page index.
    pub page: usize,
}

/// Gap between a table row's right edge and its end-of-row mark (points).
const ROW_END_GAP: f32 = 2.0;

/// Characters of context on each side of a find result.
const CONTEXT: usize = 32;

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' {
                ' '
            } else {
                c
            }
        })
        .filter(|&c| c != OBJECT)
        .collect()
}

fn mark(line: &Line, kind: FormatMarkKind, from: usize, to: usize) -> FormatMark {
    let x = crate::nav::caret_x(line, from);
    FormatMark {
        kind,
        x,
        w: (crate::nav::caret_x(line, to) - x).max(0.0),
        top: line.top,
        h: line.height,
        baseline: line.baseline,
        size: line.fragments.last().map_or(10.0, |f| f.size),
    }
}

impl Engine {
    /// Start of the first body line on page `page`, or on the next page that has one.
    fn first_pos_on(&self, page: usize) -> Option<bo_edit::Pos> {
        let pages = self.layout.document().pages.get(page..)?;
        pages.iter().flat_map(|p| &p.lines).find_map(|l| {
            let LineSource::Body(id) = l.source else {
                return None;
            };
            Some(bo_edit::Pos::new(id as usize, l.start as usize))
        })
    }

    /// The view layout.
    pub fn view_layout(&self) -> ViewLayout {
        self.view_layout
    }

    /// Formatting marks are drawn in the view.
    pub fn shows_formatting_marks(&self) -> bool {
        self.show_marks
    }

    /// The kinds of formatting marks shown (every kind while all marks are shown).
    pub fn formatting_mark_kinds(&self) -> MarkKinds {
        if self.show_marks {
            MarkKinds::all()
        } else {
            self.mark_kinds
        }
    }

    /// Formatting marks of a laid-out page (body text, table cells included).
    pub fn formatting_marks(&self, index: usize) -> Vec<FormatMark> {
        let (Some(s), Some(page)) = (
            self.session.as_ref(),
            self.layout.document().pages.get(index),
        ) else {
            return Vec::new();
        };
        let doc = s.doc();
        let paths = body_paragraphs(doc);
        let mut out = Vec::new();
        let mut cached: Option<(u32, String, Vec<usize>)> = None;
        for line in &page.lines {
            if line.source == LineSource::RowEnd {
                if let Some((_, x)) = line.carets.first() {
                    out.push(FormatMark {
                        kind: FormatMarkKind::RowEnd,
                        x: x + ROW_END_GAP,
                        w: 0.0,
                        top: line.top,
                        h: line.height,
                        baseline: line.baseline,
                        size: (line.height * 0.75).max(6.0),
                    });
                }
                continue;
            }
            let LineSource::Body(id) = line.source else {
                continue;
            };
            if line.rotation.is_some() {
                continue;
            }
            if cached.as_ref().is_none_or(|c| c.0 != id) {
                let Some(p) = paths.get(id as usize).and_then(|path| para_at(doc, path)) else {
                    continue;
                };
                let (text, spans) = para_index(p);
                // Offsets of floating pictures and shapes (anchors).
                let anchors = spans
                    .iter()
                    .filter(|sp| {
                        matches!(
                            p.runs.get(sp.run).and_then(|r| r.content.get(sp.item)),
                            Some(RunContent::Image(img)) if img.anchor.is_some()
                        )
                    })
                    .map(|sp| sp.start)
                    .collect();
                cached = Some((id, text, anchors));
            }
            let Some((_, text, anchors)) = cached.as_ref() else {
                continue;
            };
            let (start, end) = (line.start as usize, (line.end as usize).min(text.len()));
            for (off, ch) in text.get(start..end).unwrap_or("").char_indices() {
                let off = start + off;
                let kind = match ch {
                    ' ' => FormatMarkKind::Space,
                    '\u{00A0}' => FormatMarkKind::NoBreakSpace,
                    '\t' => FormatMarkKind::Tab,
                    '\u{2028}' => FormatMarkKind::LineBreak,
                    '\u{000C}' => FormatMarkKind::PageBreak,
                    '\u{000B}' => FormatMarkKind::ColumnBreak,
                    '\u{00AD}' => FormatMarkKind::OptionalHyphen,
                    OBJECT if anchors.contains(&off) => FormatMarkKind::Anchor,
                    _ => continue,
                };
                out.push(mark(line, kind, off, off + ch.len_utf8()));
            }
            if line.end as usize >= text.len() {
                // The last paragraph of a table cell ends the cell: ¤ instead of ¶.
                let cell_end = paths.get(id as usize).is_some_and(|path| {
                    path.len() >= 4
                        && blocks_at(doc, &path[..path.len() - 1])
                            .is_some_and(|b| b.len() == path[path.len() - 1] + 1)
                });
                let kind = if cell_end {
                    FormatMarkKind::CellEnd
                } else {
                    FormatMarkKind::Paragraph
                };
                let mut m = mark(line, kind, text.len(), text.len());
                m.w = 0.0;
                out.push(m);
            }
        }
        // Headers and footers (round 9).
        if let Some(sec) = doc.sections.get(page.section) {
            out.extend(crate::hf_marks::hf_marks(
                page,
                sec.page.margin_top.to_pt(),
                sec.page.margin_bottom.to_pt(),
            ));
        }
        let kinds = self.formatting_mark_kinds();
        out.retain(|m| kinds.shows(m.kind));
        out
    }

    /// List labels (`1.`, `1.1.`, bullets) of the numbered body paragraphs by paragraph id,
    /// counted in document order (§17.9 numbering, style-linked lists included): the outline
    /// view shows them before the text as the reference does.
    ///
    /// With each label: where the text starts after a tab suffix (§17.9.28 suff), in points
    /// from the label's start — the level's hanging indent (§17.3.1.12 ind), as the tab
    /// stop Print Layout uses; `0` for a space or no suffix.
    pub fn list_labels(&self) -> std::collections::HashMap<usize, (String, f32)> {
        let mut out = std::collections::HashMap::new();
        let Some(doc) = self.document() else {
            return out;
        };
        let mut counters = bo_layout::ListCounters::default();
        for id in 0..body_paragraphs(doc).len() {
            let Some(p) = bo_model::index::para_by_id(doc, id) else {
                continue;
            };
            let props = bo_layout::para_props(doc, p);
            if let Some(n) = props.num.filter(|n| n.num_id != 0) {
                if let Some((label, _, suffix)) = bo_layout::next_label(&mut counters, doc, n) {
                    let hanging = props.indent_first_line.map_or(0, |t| (-t.0).max(0));
                    let gap = if suffix == "space" || suffix == "nothing" {
                        0.0
                    } else if hanging > 0 {
                        hanging as f32 / 20.0
                    } else {
                        // No hanging indent: the next default tab stop (§17.15.1.25, 0.5").
                        36.0
                    };
                    out.insert(id, (label, gap));
                }
            }
        }
        out
    }

    /// The outline with the page of each paragraph.
    pub fn outline_items(&self) -> Vec<OutlineItem> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        let mut first_page = std::collections::HashMap::new();
        for (pi, p) in self.layout.document().pages.iter().enumerate() {
            for l in &p.lines {
                if let LineSource::Body(id) = l.source {
                    first_page.entry(id as usize).or_insert(pi);
                }
            }
        }
        s.outline()
            .into_iter()
            .map(|entry| OutlineItem {
                page: first_page.get(&entry.para).copied().unwrap_or(0),
                entry,
            })
            .collect()
    }

    /// Find results with context.
    fn find_results(&self, matches: &[Match]) -> Vec<FindResult> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        let layout = self.layout.document();
        matches
            .iter()
            .map(|m| {
                let t = s.para_text(m.para).unwrap_or_default();
                let start = m.start.min(t.len());
                let end = if m.end_para.is_some() {
                    t.len()
                } else {
                    m.end.clamp(start, t.len())
                };
                let before: String = {
                    let b = t.get(..start).unwrap_or("");
                    let n = b.chars().count();
                    b.chars().skip(n.saturating_sub(CONTEXT)).collect()
                };
                let after: String = t.get(end..).unwrap_or("").chars().take(CONTEXT).collect();
                let page = layout
                    .lines_of(m.para as u32)
                    .find(|(_, l)| (l.start as usize) <= start && start <= l.end as usize)
                    .map_or(0, |(pi, _)| pi);
                FindResult {
                    m: *m,
                    before: clean(&before).trim_start().to_owned(),
                    text: clean(t.get(start..end).unwrap_or("")),
                    after: clean(&after).trim_end().to_owned(),
                    page,
                }
            })
            .collect()
    }

    /// View commands (`None`: not one).
    pub(crate) fn view_command(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        match cmd {
            Command::SetViewLayout {
                mode,
                width,
                height,
                immersive,
                anchor_page,
            } => {
                let anchor = anchor_page.and_then(|p| self.first_pos_on(p));
                let next = ViewLayout {
                    mode: *mode,
                    immersive: if *mode == ViewMode::Immersive {
                        immersive.unwrap_or(self.view_layout.immersive)
                    } else {
                        Immersive::default()
                    },
                    width: match mode {
                        ViewMode::Web | ViewMode::Immersive | ViewMode::Read => width
                            .unwrap_or(self.view_layout.width)
                            .clamp(WEB_WIDTH.0, WEB_WIDTH.1)
                            .round(),
                        _ => 0.0,
                    },
                    height: if *mode == ViewMode::Read {
                        height
                            .unwrap_or(self.view_layout.height)
                            .clamp(READ_HEIGHT.0, READ_HEIGHT.1)
                            .round()
                    } else {
                        0.0
                    },
                };
                let mut dirty = Vec::new();
                if next != self.view_layout {
                    self.close_header_footer()?;
                    self.close_note()?;
                    self.close_text_box()?;
                    self.view_layout = next;
                    self.view_changed = true;
                    dirty = self.relayout()?;
                }
                let mut r = self.edit_result(dirty, (None, None, None), None)?;
                r.anchor_page = anchor
                    .and_then(|a| crate::nav::caret_rect(self.layout.document(), a))
                    .map(|c| c.page);
                Ok(Some(r))
            }
            Command::ShowFormattingMarks { on, kinds } => {
                let next = kinds.unwrap_or(self.mark_kinds);
                let hidden = |all: bool, k: &MarkKinds| all || k.hidden;
                let dirty = if self.show_marks == *on && next == self.mark_kinds {
                    Vec::new()
                } else if hidden(self.show_marks, &self.mark_kinds) == hidden(*on, &next) {
                    // Only marks change: the text stays where it is; redraw every page.
                    self.show_marks = *on;
                    self.mark_kinds = next;
                    (0..self.layout.document().pages.len()).collect()
                } else {
                    self.show_marks = *on;
                    self.mark_kinds = next;
                    // Hidden text (§17.3.2.41 vanish) comes and goes with the marks.
                    self.view_changed = true;
                    let mut d = self.relayout()?;
                    d.extend(0..self.layout.document().pages.len());
                    d.sort_unstable();
                    d.dedup();
                    d
                };
                Ok(Some(self.edit_result(dirty, (None, None, None), None)?))
            }
            Command::ShowTableGridlines { on } => {
                let mut dirty = Vec::new();
                if self.table_grid != *on {
                    self.set_table_grid(*on);
                    self.view_changed = true;
                    dirty = self.relayout()?;
                    dirty.extend(0..self.layout.document().pages.len());
                    dirty.sort_unstable();
                    dirty.dedup();
                }
                Ok(Some(self.edit_result(dirty, (None, None, None), None)?))
            }
            Command::HighlightMergeFields { on } => {
                let dirty = if self.highlight_fields == *on {
                    Vec::new()
                } else {
                    self.highlight_fields = *on;
                    (0..self.layout.document().pages.len()).collect()
                };
                Ok(Some(self.edit_result(dirty, (None, None, None), None)?))
            }
            Command::TableLineAt { page, x, y, reach } => {
                let line = self.line_near(*page, (*x, *y), *reach);
                let mut r = self.query_result()?;
                if let Some((rect, pen)) = line {
                    r.rects = vec![rect];
                    r.border_pen = pen;
                }
                Ok(Some(r))
            }
            Command::TableFrame { page, x, y } => {
                let frame = self.table_frame(*page, x.zip(*y));
                let mut r = self.query_result()?;
                r.table_frame = frame.map(Box::new);
                Ok(Some(r))
            }
            Command::TableRowHeight => {
                let height = self.caret_row_height();
                let mut r = self.query_result()?;
                r.count = height.and_then(|h| usize::try_from(h).ok());
                Ok(Some(r))
            }
            // Headers and footers are edited on printed pages only.
            Command::EditHeaderFooter { .. } if self.view_layout.mode != ViewMode::Print => {
                Ok(Some(self.edit_result(
                    Vec::new(),
                    (None, None, None),
                    Some("header/footer: print layout only".into()),
                )?))
            }
            Command::EncloseInfo => {
                let info = self
                    .hf
                    .as_ref()
                    .map(|h| &h.sub)
                    .or(self.note.as_ref().map(|n| &n.sub))
                    .or(self.session.as_ref())
                    .map(bo_edit::Session::enclose_info);
                let mut r = self.query_result()?;
                r.enclosed = info;
                Ok(Some(r))
            }
            Command::Outline => {
                let mut r = self.query_result()?;
                r.outline = Some(self.outline_items());
                Ok(Some(r))
            }
            Command::SetOutlineLevel { .. }
            | Command::MoveOutline { .. }
            | Command::MoveOutlineTo { .. }
            | Command::SetOutlineText { .. } => {
                self.close_header_footer()?;
                self.close_note()?;
                self.close_text_box()?;
                let s = self
                    .session
                    .as_mut()
                    .ok_or(crate::EngineError::NoDocument)?;
                let here = s.selection().focus.para;
                let res = match cmd {
                    Command::SetOutlineLevel { para, level } => {
                        s.set_outline_level(para.unwrap_or(here), *level)
                    }
                    Command::MoveOutline { para, up } => s.move_outline(para.unwrap_or(here), *up),
                    Command::MoveOutlineTo { para, before } => s.move_outline_to(*para, *before),
                    Command::SetOutlineText { para, text } => s.set_outline_text(*para, text),
                    _ => Ok(s.selection()),
                };
                let error = res.err().map(|e| e.to_string());
                let dirty = self.relayout()?;
                let mut r = self.edit_result(dirty, (None, None, None), error)?;
                r.outline = Some(self.outline_items());
                r.collab = self.collab_after_edit();
                if let Some(s) = self.session.as_ref() {
                    r.review = Some(crate::review::review_state(s, self.markup_options()));
                }
                Ok(Some(r))
            }
            Command::FindResults { query, options } => {
                let s = self
                    .session
                    .as_ref()
                    .ok_or(crate::EngineError::NoDocument)?;
                let (matches, error) = match s.find(query, options) {
                    Ok(m) => (m, None),
                    Err(e) => (Vec::new(), Some(e.to_string())),
                };
                let mut r = self.query_result()?;
                r.error = error;
                r.highlights = Some(self.match_rects(&matches));
                r.results = Some(self.find_results(&matches));
                r.count = Some(matches.len());
                r.matches = Some(matches);
                Ok(Some(r))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Command;

    fn engine(text: &str) -> Engine {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document(text), "t.docx").unwrap();
        e
    }

    fn cmd(e: &mut Engine, json: &str) -> serde_json::Value {
        serde_json::from_str(&e.command_json(json).unwrap()).unwrap()
    }

    #[test]
    fn web_layout_reflows_to_the_window_width() {
        let long = "lorem ipsum dolor sit amet consectetur ".repeat(40);
        let mut e = engine(&long);
        let print_lines = e.layout().unwrap().pages[0].lines.len();
        let r = cmd(
            &mut e,
            r#"{"cmd":"setViewLayout","mode":"web","width":300}"#,
        );
        assert_eq!(r["info"]["pages"][0]["width"].as_f64(), Some(300.0));
        let page = &e.layout().unwrap().pages[0];
        // Narrower than A4: more lines, every one inside the window (side margins 24 pt).
        assert!(page.lines.len() > print_lines);
        for l in &page.lines {
            for f in &l.fragments {
                assert!(
                    f.x >= 23.0 && f.x + f.width <= 300.0 - 23.0,
                    "{} {}",
                    f.x,
                    f.width
                );
            }
        }
        // Wider window: fewer lines. Print layout restores the A4 page.
        cmd(
            &mut e,
            r#"{"cmd":"setViewLayout","mode":"web","width":900}"#,
        );
        let wide = e.layout().unwrap().pages[0].lines.len();
        assert!(wide < page_lines(&mut e, 300.0));
        cmd(&mut e, r#"{"cmd":"setViewLayout","mode":"print"}"#);
        assert_eq!(e.layout().unwrap().pages[0].lines.len(), print_lines);
        assert!((e.layout().unwrap().pages[0].width - 595.3).abs() < 1.0);
    }

    fn page_lines(e: &mut Engine, width: f32) -> usize {
        cmd(
            e,
            &format!(r#"{{"cmd":"setViewLayout","mode":"web","width":{width}}}"#),
        );
        e.layout().unwrap().pages[0].lines.len()
    }

    #[test]
    fn web_and_draft_drop_headers_and_keep_editing() {
        let mut e = engine("one two");
        e.command(Command::EditHeaderFooter {
            page: 0,
            header: true,
        })
        .unwrap();
        e.command(Command::InsertText {
            text: "HEAD".into(),
        })
        .unwrap();
        e.command(Command::CloseHeaderFooter).unwrap();
        assert!(e.layout().unwrap().page_text(0).contains("HEAD"));
        cmd(&mut e, r#"{"cmd":"setViewLayout","mode":"draft"}"#);
        assert!(!e.layout().unwrap().page_text(0).contains("HEAD"));
        // Typing in draft view edits the document.
        cmd(&mut e, r#"{"cmd":"insertText","text":"X"}"#);
        assert!(e.layout().unwrap().page_text(0).contains('X'));
        let r = cmd(
            &mut e,
            r#"{"cmd":"editHeaderFooter","page":0,"header":true}"#,
        );
        assert!(r["error"].is_string());
        // The header is still in the document.
        cmd(&mut e, r#"{"cmd":"setViewLayout","mode":"print"}"#);
        assert!(e.layout().unwrap().page_text(0).contains("HEAD"));
    }

    #[test]
    fn formatting_marks_in_the_page_display_list() {
        let mut e = engine("");
        for c in [
            r#"{"cmd":"insertText","text":"a b"}"#,
            r#"{"cmd":"tab"}"#,
            r#"{"cmd":"insertText","text":"c"}"#,
            r#"{"cmd":"splitParagraph"}"#,
            r#"{"cmd":"insertText","text":"second"}"#,
        ] {
            cmd(&mut e, c);
        }
        let page: serde_json::Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
        assert!(page.get("marks").is_none());
        let r = cmd(&mut e, r#"{"cmd":"showFormattingMarks","on":true}"#);
        assert_eq!(r["dirty"], serde_json::json!([0]));
        let page: serde_json::Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
        let kinds: Vec<&str> = page["marks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["space", "tab", "paragraph", "paragraph"]);
        let marks = e.formatting_marks(0);
        // The space mark sits between "a" and "b"; the tab is wider than a space.
        assert!(marks[0].x > 0.0 && marks[0].w > 0.0);
        assert!(marks[1].x > marks[0].x && marks[1].w > marks[0].w);
        // The second paragraph's mark is on the next line.
        assert!(marks[3].top > marks[2].top);
        cmd(&mut e, r#"{"cmd":"showFormattingMarks","on":false}"#);
        let page: serde_json::Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
        assert!(page.get("marks").is_none());
    }

    /// Hidden text (§17.3.2.41 vanish) shows with the formatting marks, underlined with
    /// dots, and takes room on the line; printing leaves it out.
    #[test]
    fn hidden_text_shows_with_the_formatting_marks() {
        let mut e = engine("Hiện ẩn cuối");
        let text = |e: &Engine| e.layout().unwrap().page_text(0);
        // "ẩn " (4 bytes + 1) hidden.
        cmd(
            &mut e,
            r#"{"cmd":"setSelection","selection":{"anchor":{"p":0,"o":6},"focus":{"p":0,"o":11}}}"#,
        );
        let r = cmd(
            &mut e,
            r#"{"cmd":"formatText","format":{"kind":"advanced","patch":{"hidden":true}}}"#,
        );
        assert!(!text(&e).contains("ẩn"), "{}", text(&e));
        assert_eq!(r["format"]["advanced"]["hidden"], true, "{}", r["format"]);
        cmd(&mut e, r#"{"cmd":"showFormattingMarks","on":true}"#);
        assert!(text(&e).contains("ẩn"), "{}", text(&e));
        let dotted = e.layout().unwrap().pages[0]
            .lines
            .iter()
            .flat_map(|l| l.fragments.iter())
            .filter(|f| f.text.contains("ẩn"))
            .all(|f| f.underline == bo_model::Underline::Dotted);
        assert!(dotted);
        // Not printed even while shown.
        let sheets = e
            .print_sheets(&crate::print::PrintOptions::default())
            .unwrap();
        let printed: String = sheets[0]
            .commands
            .iter()
            .filter_map(|c| match c {
                bo_render::Command::Glyphs { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            printed.contains("Hiện") && !printed.contains("ẩn"),
            "{printed}"
        );
        assert!(text(&e).contains("ẩn"), "the view keeps showing it");
        cmd(&mut e, r#"{"cmd":"showFormattingMarks","on":false}"#);
        assert!(!text(&e).contains("ẩn"));
    }

    /// With the formatting marks, a table cell's last paragraph ends with ¤ (not ¶)
    /// and each row has a ¤ right of its last cell.
    #[test]
    fn cell_and_row_end_marks() {
        let mut e = engine("");
        cmd(&mut e, r#"{"cmd":"insertTable","rows":2,"cols":3}"#);
        cmd(&mut e, r#"{"cmd":"insertText","text":"a"}"#);
        cmd(&mut e, r#"{"cmd":"splitParagraph"}"#);
        cmd(&mut e, r#"{"cmd":"insertText","text":"b"}"#);
        cmd(&mut e, r#"{"cmd":"showFormattingMarks","on":true}"#);
        let marks = e.formatting_marks(0);
        let count = |k: FormatMarkKind| marks.iter().filter(|m| m.kind == k).count();
        assert_eq!(count(FormatMarkKind::CellEnd), 6);
        assert_eq!(count(FormatMarkKind::RowEnd), 2);
        // The first cell's first paragraph ("a") keeps its ¶; the paragraph after the
        // table too.
        assert_eq!(count(FormatMarkKind::Paragraph), 2);
        let cells: Vec<&FormatMark> = marks
            .iter()
            .filter(|m| m.kind == FormatMarkKind::CellEnd)
            .collect();
        let rows: Vec<&FormatMark> = marks
            .iter()
            .filter(|m| m.kind == FormatMarkKind::RowEnd)
            .collect();
        // Each row mark is right of every cell mark of its row, one row below the other.
        let right = cells.iter().map(|m| m.x).fold(0.0, f32::max);
        assert!(rows.iter().all(|r| r.x > right), "{rows:?} {right}");
        assert!(rows[1].top > rows[0].top);
        let page: serde_json::Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
        let kinds: Vec<&str> = page["marks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["kind"].as_str().unwrap())
            .collect();
        assert!(kinds.contains(&"cellEnd") && kinds.contains(&"rowEnd"));
    }

    #[test]
    fn list_labels_number_style_linked_headings() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/doc/lists-04-heading-linked.docx"
        ))
        .unwrap();
        let mut e = Engine::with_bundled_fonts();
        e.open(&bytes, "h.docx").unwrap();
        let labels = e.list_labels();
        let mut v: Vec<(usize, (String, f32))> = labels.into_iter().collect();
        v.sort_by_key(|(id, _)| *id);
        let texts: Vec<&str> = v.iter().map(|(_, l)| l.0.as_str()).collect();
        assert_eq!(texts, ["1.", "1.1.", "1.2.", "2.", "2.1."], "{v:?}");
    }

    #[test]
    fn outline_commands_move_headings_and_undo() {
        let mut e = engine("A\na\nB\nb");
        cmd(&mut e, r#"{"cmd":"setOutlineLevel","para":0,"level":0}"#);
        let r = cmd(&mut e, r#"{"cmd":"setOutlineLevel","para":2,"level":0}"#);
        let levels: Vec<Option<u64>> = r["outline"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["level"].as_u64())
            .collect();
        assert_eq!(levels, [Some(0), None, Some(0), None]);
        assert_eq!(r["outline"][2]["page"], 0);
        let r = cmd(&mut e, r#"{"cmd":"moveOutline","para":2,"up":true}"#);
        let texts: Vec<&str> = r["outline"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["text"].as_str().unwrap())
            .collect();
        assert_eq!(texts, ["B", "b", "A", "a"]);
        assert_eq!(r["selection"]["focus"]["p"], 0);
        cmd(&mut e, r#"{"cmd":"undo"}"#);
        let r = cmd(&mut e, r#"{"cmd":"outline"}"#);
        assert_eq!(r["outline"][0]["text"], "A");
        // Drag A (with "a") to the end.
        let r = cmd(&mut e, r#"{"cmd":"moveOutlineTo","para":0}"#);
        assert_eq!(r["outline"][0]["text"], "B");
        assert_eq!(r["outline"][3]["text"], "a");
    }

    #[test]
    fn find_results_carry_context_and_pages() {
        let mut e = engine("the quick brown fox\njumps over the lazy dog");
        let r = cmd(&mut e, r#"{"cmd":"findResults","query":"the"}"#);
        let res = r["results"].as_array().unwrap();
        assert_eq!(res.len(), 2);
        assert_eq!(res[0]["text"], "the");
        assert_eq!(res[0]["after"], " quick brown fox");
        assert_eq!(res[1]["before"], "jumps over ");
        assert_eq!(res[1]["match"]["p"], 1);
        assert_eq!(res[1]["page"], 0);
        assert_eq!(r["highlights"].as_array().unwrap().len(), 2);
    }
}
