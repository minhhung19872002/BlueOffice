//! Page setup, headers/footers, footnotes/endnotes, Format Painter, Clear
//! Formatting and Paste Special.
//!
//! Section properties: ECMA-376 Part 1, §17.6.13 pgSz, §17.6.11 pgMar, §17.6.4 cols,
//! §17.10 headers and footers (§17.10.6 titlePg, §17.15.1.35 evenAndOddHeaders);
//! notes: §17.11 (§17.11.14 footnoteReference, §17.11.13 footnoteRef).

use crate::para::{self, Atom};
use crate::{effective_run, html, EditError, Op, Result, SectionState, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{
    Block, Columns, HalfPoints, NotePos, NoteProps, NoteRestart, NumFormat, PageSetup, ParaProps,
    Paragraph, Run, RunContent, RunProps, Twips, Underline, VertAlign,
};
use serde::{Deserialize, Serialize};

/// Page setup sent by hosts (twips).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSetupSpec {
    /// §17.6.13 pgSz @w:w / @w:h (orientation follows from width > height).
    pub width: i32,
    /// Page height.
    pub height: i32,
    /// §17.6.11 pgMar.
    pub margin_top: i32,
    /// Bottom margin.
    pub margin_bottom: i32,
    /// Left margin.
    pub margin_left: i32,
    /// Right margin.
    pub margin_right: i32,
    /// §17.6.11 pgMar @w:header / @w:footer: distance of the header/footer from the edge.
    pub header: i32,
    /// Footer distance from the page bottom.
    pub footer: i32,
    /// §17.6.4 cols @w:num / @w:space.
    #[serde(default = "one")]
    pub columns: u16,
    /// Space between columns.
    #[serde(default = "half_inch")]
    pub column_space: i32,
    /// §17.6.11 pgMar @w:gutter (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutter: Option<i32>,
    /// §17.6.23 vAlign (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_align: Option<bo_model::PageVAlign>,
    /// §17.11.16 noEndnote (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_endnote: Option<bool>,
    /// §17.6.22 type: how the section starts (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<SectionStart>,
    /// §17.10.6 titlePg: different first page (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_page: Option<bool>,
    /// §17.15.1.35 evenAndOddHeaders, document-wide (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub even_and_odd: Option<bool>,
    /// §17.15.1.57 mirrorMargins, document-wide (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_margins: Option<bool>,
    /// §17.15.1.49 gutterAtTop, document-wide (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutter_top: Option<bool>,
    /// §17.15.1.65 printTwoOnOne, document-wide (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_on_one: Option<bool>,
    /// §17.15.1.13 bookFoldPrinting, document-wide (unset = unchanged).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book_fold: Option<bool>,
}

/// How a section starts (§17.18.77 `ST_SectionMark`), as hosts name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionStart {
    /// Same page.
    Continuous,
    /// Next column.
    NextColumn,
    /// Next page.
    NextPage,
    /// Next even page.
    EvenPage,
    /// Next odd page.
    OddPage,
}

impl SectionStart {
    fn model(self) -> bo_model::SectionBreak {
        match self {
            SectionStart::Continuous => bo_model::SectionBreak::Continuous,
            SectionStart::NextColumn => bo_model::SectionBreak::NextColumn,
            SectionStart::NextPage => bo_model::SectionBreak::NextPage,
            SectionStart::EvenPage => bo_model::SectionBreak::EvenPage,
            SectionStart::OddPage => bo_model::SectionBreak::OddPage,
        }
    }
}

fn one() -> u16 {
    1
}

fn half_inch() -> i32 {
    720
}

/// Sections a page setup applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetupScope {
    /// The section holding the caret.
    #[default]
    Section,
    /// Every section.
    Document,
    /// From the caret on (Page Setup › Apply to: This point forward): a next-page section
    /// break before the caret's paragraph (none at a section's start), then that section
    /// and every later one.
    Forward,
}

/// Paste Special options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteMode {
    /// Keep the source formatting (internal format or HTML).
    #[default]
    Keep,
    /// Take the destination's definition of the styles both documents have, keep the rest: what
    /// the desktop word processor does with content of another document unless asked otherwise.
    /// The same as [`PasteMode::Keep`] within a document.
    Styles,
    /// Take the destination's formatting, keep bold/italic/underline/strike/sub/sup.
    Merge,
    /// Unformatted text.
    Text,
    /// The clipboard text (a URL or e-mail address) as a hyperlink (§17.16.22).
    Link,
}

/// A footnote or endnote for the notes pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteInfo {
    /// Note id (`@w:id`).
    pub id: i32,
    /// `true` for an endnote, `false` for a footnote.
    pub endnote: bool,
    /// Text without the note mark (paragraphs joined by `\n`).
    pub text: String,
    /// Body paragraph holding the reference (when referenced).
    pub para: Option<usize>,
    /// Byte offset of the reference in that paragraph's index text (Next / Previous
    /// Footnote move to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
}

/// Footnote/endnote options sent by hosts (§17.11.11 footnotePr, §17.11.4 endnotePr).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteOptions {
    /// §17.11.21 / §17.11.22 pos.
    #[serde(default)]
    pub pos: Option<NotePos>,
    /// §17.11.17 numFmt (`ST_NumberFormat` name, e.g. `lowerRoman`).
    #[serde(default)]
    pub fmt: Option<String>,
    /// §17.11.20 numStart.
    #[serde(default)]
    pub start: Option<u32>,
    /// §17.11.19 numRestart.
    #[serde(default)]
    pub restart: Option<NoteRestart>,
}

/// Formatting picked by the Format Painter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PickedFormat {
    /// Character formatting.
    pub run: RunProps,
    /// Paragraph formatting, picked when the source was a caret or whole paragraphs.
    pub para: Option<ParaProps>,
}

impl PageSetupSpec {
    /// Clamp to sane values: at least 1 inch of text area each way, margins ≥ 0.
    fn apply(self, page: &mut PageSetup, cols: &mut Columns) {
        let w = self.width.clamp(1440, 31_680);
        let h = self.height.clamp(1440, 31_680);
        let ml = self.margin_left.clamp(0, w - 720);
        let mr = self.margin_right.clamp(0, w - ml - 720);
        let mt = self.margin_top.clamp(0, h - 720);
        let mb = self.margin_bottom.clamp(0, h - mt - 720);
        *page = PageSetup {
            width: Twips(w),
            height: Twips(h),
            margin_top: Twips(mt),
            margin_bottom: Twips(mb),
            margin_left: Twips(ml),
            margin_right: Twips(mr),
            header: Twips(self.header.clamp(0, h / 2)),
            footer: Twips(self.footer.clamp(0, h / 2)),
        };
        // Same number and spacing: keep the column widths and the separator line.
        let count = self.columns.clamp(1, 45);
        let space = Twips(self.column_space.clamp(0, 5760));
        if cols.len() != usize::from(count) || cols.space != space {
            *cols = Columns {
                separator: cols.separator,
                ..Columns::equal(count, space)
            };
        }
    }
}

/// Header/footer variant (§17.18.36 `ST_HdrFtr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HfVariant {
    /// Header/footer of all other pages.
    #[default]
    Default,
    /// Header/footer of the first page (with `titlePg`).
    First,
    /// Header/footer of even pages (with `evenAndOddHeaders`).
    Even,
}

/// Blocks a header/footer set holds for a variant.
pub fn hf_slot(set: &bo_model::HeaderFooter, v: HfVariant) -> Option<&Vec<Block>> {
    match v {
        HfVariant::Default => set.default.as_ref(),
        HfVariant::First => set.first.as_ref(),
        HfVariant::Even => set.even.as_ref(),
    }
}

pub(crate) fn hf_slot_mut(
    set: &mut bo_model::HeaderFooter,
    v: HfVariant,
) -> &mut Option<Vec<Block>> {
    match v {
        HfVariant::Default => &mut set.default,
        HfVariant::First => &mut set.first,
        HfVariant::Even => &mut set.even,
    }
}

/// Header/footer content shown for a variant of section `si`: its own or the one
/// inherited from a previous section (§17.10.5).
pub fn effective_hf(
    doc: &bo_model::Document,
    si: usize,
    header: bool,
    v: HfVariant,
) -> Option<Vec<Block>> {
    let n = doc.sections.len();
    if n == 0 {
        return None;
    }
    doc.sections[..=si.min(n - 1)]
        .iter()
        .rev()
        .find_map(|s| hf_slot(if header { &s.headers } else { &s.footers }, v).cloned())
}

/// The section a header/footer variant of section `si` is taken from (§17.10.5):
/// the nearest section at or before `si` defining it, the first section when none
/// does (editing a linked header changes the one it is linked to).
pub fn hf_source(doc: &bo_model::Document, si: usize, header: bool, v: HfVariant) -> usize {
    let n = doc.sections.len();
    if n == 0 {
        return 0;
    }
    (0..=si.min(n - 1))
        .rev()
        .find(|&i| {
            let s = &doc.sections[i];
            hf_slot(if header { &s.headers } else { &s.footers }, v).is_some()
        })
        .unwrap_or(0)
}

/// The variant of section `si` is linked to the previous section (no own reference).
pub fn hf_linked(doc: &bo_model::Document, si: usize, header: bool, v: HfVariant) -> bool {
    si > 0
        && doc
            .sections
            .get(si)
            .is_some_and(|s| hf_slot(if header { &s.headers } else { &s.footers }, v).is_none())
}

/// Note references (endnote?, id) in `blocks`, table cells included.
pub fn note_refs(blocks: &[Block], out: &mut Vec<(bool, i32)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    for c in &r.content {
                        match c {
                            RunContent::FootnoteRef(id) => out.push((false, *id)),
                            RunContent::EndnoteRef(id) => out.push((true, *id)),
                            _ => {}
                        }
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        note_refs(&cell.blocks, out);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// Text of note blocks without the note mark.
fn note_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter_map(Block::as_paragraph)
        .map(|p| {
            let mut s = String::new();
            for r in &p.runs {
                for c in &r.content {
                    if !matches!(c, RunContent::NoteMark) {
                        c.push_text(&mut s);
                    }
                }
            }
            s
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_start()
        .to_owned()
}

/// A note paragraph: the note mark (superscript), a space and `text` (§17.11.13).
fn note_paragraph(doc: &bo_model::Document, endnote: bool, text: &str) -> Paragraph {
    let (pstyle, cstyle) = if endnote {
        ("EndnoteText", "EndnoteReference")
    } else {
        ("FootnoteText", "FootnoteReference")
    };
    let mark = mark_props(doc, cstyle);
    let body = RunProps {
        size: doc.style(pstyle).is_none().then_some(HalfPoints(20)),
        ..RunProps::default()
    };
    let mut runs = vec![Run {
        props: mark,
        content: vec![RunContent::NoteMark],
    }];
    runs.push(Run::text(format!(" {text}"), body));
    Paragraph::new(
        ParaProps {
            style: doc.style(pstyle).map(|_| pstyle.to_owned()),
            ..ParaProps::default()
        },
        runs,
    )
}

/// Properties of a note reference: the reference character style when defined,
/// else direct superscript (§17.3.2.42 vertAlign).
fn mark_props(doc: &bo_model::Document, style: &str) -> RunProps {
    if doc.style(style).is_some() {
        RunProps {
            style: Some(style.to_owned()),
            ..RunProps::default()
        }
    } else {
        RunProps {
            vert_align: Some(VertAlign::Superscript),
            ..RunProps::default()
        }
    }
}

/// Top-level blocks (section, index) that refer to footnote `id` (§17.11.14
/// footnoteReference).
fn footnote_blocks(doc: &bo_model::Document, id: i32) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = body_paragraphs(doc)
        .iter()
        .filter(|path| {
            para_at(doc, path).is_some_and(|p| {
                (p.runs.iter().flat_map(|r| &r.content))
                    .any(|c| matches!(c, RunContent::FootnoteRef(n) if *n == id))
            })
        })
        .filter_map(|path| Some((*path.first()?, *path.get(1)?)))
        .collect();
    out.dedup();
    out
}

impl Session {
    /// Page setup of the section holding the caret.
    pub fn section_state(&self) -> SectionState {
        let at = self.selection.ordered().0;
        let si = bo_model::index::para_path(&self.doc, at.para)
            .and_then(|p| p.first().copied())
            .unwrap_or(0);
        self.section_state_of(si)
    }

    /// [`Self::section_state`] of section `si`.
    pub fn section_state_of(&self, si: usize) -> SectionState {
        let Some(s) = self.doc.sections.get(si) else {
            return SectionState::default();
        };
        let p = &s.page;
        SectionState {
            index: si,
            count: self.doc.sections.len(),
            width: p.width.0,
            height: p.height.0,
            margin_top: p.margin_top.0,
            margin_bottom: p.margin_bottom.0,
            margin_left: p.margin_left.0,
            margin_right: p.margin_right.0,
            header: p.header.0,
            footer: p.footer.0,
            columns: s.columns.count,
            column_space: s.columns.space.0,
            column_widths: match &s.columns.cols[..] {
                [a, b, ..] => Some([a.width.0, b.width.0]),
                _ => None,
            },
            line_numbers: s.line_numbers.map(|n| n.restart),
            auto_hyphenation: self.doc.hyphenation.auto,
            title_page: s.title_page,
            even_and_odd: self.doc.even_and_odd_headers,
            footnote_restart: self.doc.footnote_props(si).restart,
            footnote_pos: self.doc.footnote_props(si).pos,
        }
    }

    /// Numbering and placement of the footnotes and endnotes at the caret.
    #[must_use]
    pub fn note_setup(&self) -> crate::NoteSetup {
        let si = self.section_state().index;
        let of = |p: NoteProps| NoteOptions {
            pos: p.pos,
            fmt: p.fmt.map(|f| f.as_str().to_owned()),
            start: p.start,
            restart: p.restart,
        };
        crate::NoteSetup {
            footnotes: of(self.doc.footnote_props(si)),
            endnotes: of(self.doc.endnote_props(si)),
        }
    }

    /// Footnote (`endnote` false) or endnote numbering and placement of the caret's
    /// section or every section (§17.11.11 footnotePr, §17.11.4 endnotePr; one undo step).
    pub fn set_note_options(
        &mut self,
        endnote: bool,
        spec: &NoteOptions,
        scope: SetupScope,
    ) -> Result<()> {
        let current = self.section_state().index;
        let targets: Vec<usize> = match scope {
            SetupScope::Section => vec![current],
            SetupScope::Document => (0..self.doc.sections.len()).collect(),
            SetupScope::Forward => (current..self.doc.sections.len()).collect(),
        };
        let np = NoteProps {
            pos: spec.pos,
            fmt: spec.fmt.as_deref().map(NumFormat::parse),
            start: spec.start,
            restart: spec.restart,
        };
        self.edit(|tx, sel| {
            for si in targets {
                let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
                let mut new = old.clone();
                if endnote {
                    new.endnote_pr = np.clone();
                } else {
                    new.footnote_pr = np.clone();
                }
                if new != old {
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// Apply a page setup to the caret's section or the whole document (one undo step).
    pub fn set_page_setup(&mut self, spec: PageSetupSpec, scope: SetupScope) -> Result<()> {
        self.set_page_setup_at(self.section_state().index, spec, scope)
    }

    /// [`Self::set_page_setup`] with `current` as the section of [`SetupScope::Section`].
    pub fn set_page_setup_at(
        &mut self,
        mut current: usize,
        spec: PageSetupSpec,
        scope: SetupScope,
    ) -> Result<()> {
        let caret = self.selection().ordered().0.para;
        self.edit(|tx, sel| {
            if scope == SetupScope::Forward {
                // Split before the caret's top-level block unless it starts the section.
                let paths = tx.paths();
                let path = crate::path_of(tx.doc, &paths, caret)?;
                let (si, bi) = (path[0], path.get(1).copied().unwrap_or(0));
                current = si;
                if bi > 0 {
                    let sec = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
                    let mut first = sec.clone();
                    first.blocks = sec.blocks[..bi].to_vec();
                    first.src = None;
                    let mut second = sec.clone();
                    second.blocks = sec.blocks[bi..].to_vec();
                    second.break_type = bo_model::SectionBreak::NextPage;
                    second.src = None;
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![sec],
                        insert: vec![first, second],
                    })?;
                    current = si + 1;
                }
            }
            let targets: Vec<usize> = match scope {
                SetupScope::Section => vec![current],
                SetupScope::Document => (0..tx.doc.sections.len()).collect(),
                SetupScope::Forward => (current..tx.doc.sections.len()).collect(),
            };
            for si in targets {
                let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
                let mut new = old.clone();
                spec.apply(&mut new.page, &mut new.columns);
                if let Some(g) = spec.gutter {
                    new.layout.gutter = Twips(g.clamp(0, 31_680));
                }
                if let Some(v) = spec.v_align {
                    new.layout.v_align = v;
                }
                if let Some(on) = spec.no_endnote {
                    new.layout.no_endnote = on;
                }
                if let Some(t) = spec.title_page {
                    new.title_page = t;
                }
                // The first section's start is not shown by the reference (always a new page).
                if let Some(b) = spec
                    .start
                    .filter(|_| si > 0 || scope != SetupScope::Document)
                {
                    new.break_type = b.model();
                }
                if new != old && new.change.is_none() {
                    // §17.13.5.32 sectPrChange: the page setup before the tracked change.
                    if let Some(tr) = tx.track.as_mut() {
                        new.change = Some(Box::new(old.change_snapshot(tr.mark().info)));
                    }
                }
                if new != old {
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            if let Some(e) = spec.even_and_odd {
                if tx.doc.even_and_odd_headers != e {
                    tx.push(Op::EvenAndOddHeaders {
                        old: tx.doc.even_and_odd_headers,
                        new: e,
                    })?;
                }
            }
            let old = tx.doc.pages;
            let mut pages = old;
            for (slot, v) in [
                (&mut pages.mirror_margins, spec.mirror_margins),
                (&mut pages.gutter_at_top, spec.gutter_top),
                (&mut pages.two_on_one, spec.two_on_one),
                (&mut pages.book_fold, spec.book_fold),
            ] {
                if let Some(v) = v {
                    *slot = v;
                }
            }
            if pages != old {
                tx.push(Op::Pages { old, new: pages })?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// "Different first page" (§17.10.6 titlePg) for section `si` and "different odd &
    /// even pages" (§17.15.1.35 evenAndOddHeaders, document-wide).
    pub fn set_header_options(
        &mut self,
        si: usize,
        title_page: Option<bool>,
        even_and_odd: Option<bool>,
    ) -> Result<()> {
        self.edit(|tx, sel| {
            if let Some(t) = title_page {
                let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
                if old.title_page != t {
                    let mut new = old.clone();
                    new.title_page = t;
                    if new.change.is_none() {
                        if let Some(tr) = tx.track.as_mut() {
                            new.change = Some(Box::new(old.change_snapshot(tr.mark().info)));
                        }
                    }
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            if let Some(e) = even_and_odd {
                if tx.doc.even_and_odd_headers != e {
                    tx.push(Op::EvenAndOddHeaders {
                        old: tx.doc.even_and_odd_headers,
                        new: e,
                    })?;
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// Replace a header (`header`) or footer of section `si` (one undo step).
    pub fn set_header_footer(
        &mut self,
        si: usize,
        header: bool,
        v: HfVariant,
        blocks: Vec<Block>,
    ) -> Result<()> {
        self.edit(|tx, sel| {
            let s = tx.doc.sections.get(si).ok_or(EditError::BadPath)?;
            let set = if header { &s.headers } else { &s.footers };
            let old = hf_slot(set, v).cloned();
            if old.as_ref() != Some(&blocks) {
                tx.push(Op::HeaderFooter {
                    index: si,
                    header,
                    variant: v,
                    old,
                    new: Some(blocks),
                })?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// The last step (`undo`), or the next one to redo, changes headers, footers or how pages
    /// take them, and no text of the document: which header (`true`) or footer it changes, with
    /// its section, or `None` inside when it is neither alone.
    pub fn header_step(&self, undo: bool) -> Option<Option<(usize, bool)>> {
        let stack = if undo { &self.undo } else { &self.redo };
        let mut place = None;
        let mut found = false;
        for op in &stack.last()?.ops {
            match op {
                Op::HeaderFooter { index, header, .. } => {
                    found = true;
                    place = Some((*index, *header));
                }
                Op::Sections {
                    index,
                    remove,
                    insert,
                } if remove.len() == insert.len()
                    && remove.iter().zip(insert).all(|(a, b)| a.blocks == b.blocks) =>
                {
                    found = true;
                    for (i, (a, b)) in remove.iter().zip(insert).enumerate() {
                        if a.headers != b.headers {
                            place = Some((index + i, true));
                        } else if a.footers != b.footers {
                            place = Some((index + i, false));
                        }
                    }
                }
                Op::EvenAndOddHeaders { .. } => found = true,
                // What the new content brings along.
                Op::Media { .. } | Op::Styles { .. } | Op::Numbering { .. } => {}
                _ => return None,
            }
        }
        found.then_some(place)
    }

    /// "Link to previous" for a header/footer variant of section `si` (one undo step).
    ///
    /// ECMA-376 Part 1, §17.10.5 headerReference: a section without a reference of a
    /// type inherits that type from the previous section. Linking removes the
    /// section's own reference; unlinking gives it a copy of the inherited content.
    /// The first section has no previous one.
    pub fn set_header_link(
        &mut self,
        si: usize,
        header: bool,
        v: HfVariant,
        linked: bool,
    ) -> Result<()> {
        if si == 0 {
            return Err(EditError::Unsupported(
                "the first section has no previous section".into(),
            ));
        }
        let content = if linked {
            None
        } else {
            let mut b = effective_hf(&self.doc, si, header, v).unwrap_or_default();
            if b.is_empty() {
                b.push(Block::Paragraph(Paragraph::default()));
            }
            Some(b)
        };
        self.edit(|tx, sel| {
            let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
            let mut new = old.clone();
            let set = if header {
                &mut new.headers
            } else {
                &mut new.footers
            };
            let slot = hf_slot_mut(set, v);
            if slot.is_some() != content.is_some() {
                *slot = content;
            }
            if new != old {
                tx.push(Op::Sections {
                    index: si,
                    remove: vec![old],
                    insert: vec![new],
                })?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// Show `blocks` as a header/footer without recording history (live preview while
    /// the header is edited; [`Session::set_header_footer`] records the final change).
    pub fn preview_header_footer(
        &mut self,
        si: usize,
        header: bool,
        v: HfVariant,
        blocks: Option<Vec<Block>>,
    ) {
        if let Some(s) = self.doc.sections.get_mut(si) {
            let set = if header {
                &mut s.headers
            } else {
                &mut s.footers
            };
            *hf_slot_mut(set, v) = blocks;
            self.version += 1;
            // Not an op: the layout decorates the pages from this section on again.
            self.changes.mark_headers(si);
        }
    }

    // -------------------------------------------------------------- notes

    /// Footnotes and endnotes in reference order.
    pub fn notes(&self) -> Vec<NoteInfo> {
        let paths = body_paragraphs(&self.doc);
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (id, path) in paths.iter().enumerate() {
            let Some(p) = para_at(&self.doc, path) else {
                continue;
            };
            let mut at = 0usize;
            for r in &p.runs {
                for c in &r.content {
                    let here = at;
                    at += bo_model::index::item_text(c).len();
                    let (end, nid) = match c {
                        RunContent::FootnoteRef(n) => (false, *n),
                        RunContent::EndnoteRef(n) => (true, *n),
                        _ => continue,
                    };
                    let map = if end {
                        &self.doc.endnotes
                    } else {
                        &self.doc.footnotes
                    };
                    if let Some(b) = map.get(&nid) {
                        if seen.insert((end, nid)) {
                            out.push(NoteInfo {
                                id: nid,
                                endnote: end,
                                text: note_text(b),
                                para: Some(id),
                                offset: Some(here),
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Insert a footnote (or endnote) reference at the caret with a new note holding
    /// `text`; returns the note id.
    pub fn insert_note(&mut self, endnote: bool, text: &str) -> Result<i32> {
        let map = if endnote {
            &self.doc.endnotes
        } else {
            &self.doc.footnotes
        };
        // Ids -1/0 (and 1 in older files) are separators (§17.11.23).
        let id = crate::seeded_id(
            map.keys().copied().max().unwrap_or(0).max(1) + 1,
            self.id_seed,
        );
        let mut new_map = map.clone();
        new_map.insert(
            id,
            vec![Block::Paragraph(note_paragraph(&self.doc, endnote, text))],
        );
        let old_map = map.clone();
        let mark = mark_props(
            &self.doc,
            if endnote {
                "EndnoteReference"
            } else {
                "FootnoteReference"
            },
        );
        self.leave_floating_object();
        self.edit(|tx, sel| {
            tx.push(Op::Notes {
                endnote,
                old: old_map,
                new: new_map,
            })?;
            let (a, b) = sel.ordered();
            let at = tx.delete_range(a, b)?;
            let (_, _, atoms) = tx.atoms(at.para)?;
            let base = para::props_at(&atoms, at.offset);
            let props = RunProps {
                style: mark.style.clone(),
                vert_align: mark.vert_align,
                ..base
            };
            let c = if endnote {
                RunContent::EndnoteRef(id)
            } else {
                RunContent::FootnoteRef(id)
            };
            Ok(Selection::caret(tx.insert_atoms(at, vec![(props, c)])?))
        })?;
        Ok(id)
    }

    /// Content of a footnote or endnote.
    pub fn note_blocks(&self, endnote: bool, id: i32) -> Option<&Vec<Block>> {
        if endnote {
            self.doc.endnotes.get(&id)
        } else {
            self.doc.footnotes.get(&id)
        }
    }

    /// Replace the content of a note (one undo step; edited in place on the page).
    pub fn set_note_blocks(&mut self, endnote: bool, id: i32, blocks: Vec<Block>) -> Result<()> {
        let map = if endnote {
            &self.doc.endnotes
        } else {
            &self.doc.footnotes
        };
        if !map.contains_key(&id) {
            return Err(EditError::Unsupported(format!("no note {id}")));
        }
        if map.get(&id) == Some(&blocks) {
            return Ok(());
        }
        let old_map = map.clone();
        let mut new_map = old_map.clone();
        new_map.insert(id, blocks);
        self.edit(|tx, sel| {
            tx.push(Op::Notes {
                endnote,
                old: old_map,
                new: new_map,
            })?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// Show `blocks` as the content of a note without recording history (live display
    /// while the note is edited; [`Session::set_note_blocks`] records the change).
    pub fn preview_note(&mut self, endnote: bool, id: i32, blocks: Vec<Block>) {
        let map = if endnote {
            &mut self.doc.endnotes
        } else {
            &mut self.doc.footnotes
        };
        if let Some(b) = map.get_mut(&id) {
            *b = blocks;
            self.version += 1;
            // Not an op. The page of a footnote follows from the block that refers to it;
            // endnotes stand at the end of the text.
            let blocks = if endnote {
                Vec::new()
            } else {
                footnote_blocks(&self.doc, id)
            };
            if blocks.is_empty() {
                self.changes.mark_all();
                return;
            }
            for (si, bi) in blocks {
                self.changes.splice(si, bi, 1, 1);
            }
            self.changes.mark_footnote(id);
        }
    }

    /// Replace the text of a note (one paragraph per line, the note mark is kept).
    pub fn set_note_text(&mut self, endnote: bool, id: i32, text: &str) -> Result<()> {
        let map = if endnote {
            &self.doc.endnotes
        } else {
            &self.doc.footnotes
        };
        let Some(old) = map.get(&id) else {
            return Err(EditError::Unsupported(format!("no note {id}")));
        };
        if note_text(old) == text {
            return Ok(());
        }
        // Keep the first paragraph's properties and the note mark's run properties.
        let first = old.iter().find_map(Block::as_paragraph);
        let mut lines = text.split('\n');
        let mut blocks = Vec::new();
        let head = note_paragraph(&self.doc, endnote, lines.next().unwrap_or(""));
        let head = match first {
            Some(p) => {
                let mark = p
                    .runs
                    .iter()
                    .find(|r| r.content.contains(&RunContent::NoteMark))
                    .map(|r| r.props.clone());
                let body = p
                    .runs
                    .iter()
                    .find(|r| r.content.iter().any(|c| matches!(c, RunContent::Text(_))))
                    .map(|r| r.props.clone());
                let mut q = head;
                q.props = ParaProps {
                    unknown: Vec::new(),
                    ..p.props.clone()
                };
                if let (Some(m), Some(r)) = (mark, q.runs.first_mut()) {
                    r.props = m;
                }
                if let (Some(b), Some(r)) = (body, q.runs.get_mut(1)) {
                    r.props = b;
                }
                q
            }
            None => head,
        };
        let props = head.props.clone();
        let body = head
            .runs
            .get(1)
            .map(|r| r.props.clone())
            .unwrap_or_default();
        blocks.push(Block::Paragraph(head));
        for l in lines {
            blocks.push(Block::Paragraph(Paragraph::new(
                props.clone(),
                vec![Run::text(l, body.clone())],
            )));
        }
        let mut new_map = map.clone();
        new_map.insert(id, blocks);
        let old_map = map.clone();
        self.edit(|tx, sel| {
            tx.push(Op::Notes {
                endnote,
                old: old_map,
                new: new_map,
            })?;
            Ok(sel)
        })?;
        Ok(())
    }

    // -------------------------------------------------------------- clear / painter

    /// Clear Formatting: remove direct character formatting of the selection and the
    /// paragraph formatting and style of the touched paragraphs (one undo step).
    pub fn clear_formatting(&mut self) -> Result<Selection> {
        let sel = self.selection;
        let ranges = self.selected_ranges(sel);
        let ids: Vec<usize> = ranges.iter().map(|r| r.0).collect();
        self.edit(|tx, sel| {
            for (id, s, e) in ranges {
                let (path, p, mut atoms) = tx.atoms(id)?;
                if s < e {
                    para::format(&mut atoms, s, e, &|r| {
                        let (link, link_extra) = (r.link.take(), r.link_extra.take());
                        let (ins, del) = (r.ins.take(), r.del.take());
                        *r = RunProps {
                            link,
                            link_extra,
                            ins,
                            del,
                            ..RunProps::default()
                        };
                    });
                }
                let mut q = para::with_atoms(&p, atoms);
                if ids.contains(&id) {
                    let pr = &mut q.props;
                    *pr = ParaProps {
                        unknown: std::mem::take(&mut pr.unknown),
                        mark_ins: pr.mark_ins.take(),
                        mark_del: pr.mark_del.take(),
                        change: pr.change.take(),
                        num: pr.num.take(),
                        ..ParaProps::default()
                    };
                }
                tx.replace_para(&path, q)?;
            }
            Ok(sel)
        })
    }

    /// Format Painter: remember the formatting at the selection start. Paragraph
    /// formatting is included when nothing or whole paragraphs are selected.
    pub fn pick_format(&mut self) -> PickedFormat {
        let (a, b) = self.selection.ordered();
        let paths = body_paragraphs(&self.doc);
        let Some(p) = paths.get(a.para).and_then(|path| para_at(&self.doc, path)) else {
            return PickedFormat::default();
        };
        let atoms = para::flatten(p);
        let probe = if a == b { a.offset } else { a.offset + 1 };
        let run = para::props_at(&atoms, probe).without_revisions();
        let run = RunProps { link: None, ..run };
        let whole = a == b
            || (a.offset == 0 && self.para_text(b.para).is_some_and(|t| b.offset >= t.len()));
        let picked = PickedFormat {
            run,
            para: whole.then(|| ParaProps {
                unknown: Vec::new(),
                mark_ins: None,
                mark_del: None,
                change: None,
                ..p.props.clone()
            }),
        };
        self.painter = Some(picked.clone());
        picked
    }

    /// The picked Format Painter formatting, if any.
    pub fn picked_format(&self) -> Option<&PickedFormat> {
        self.painter.as_ref()
    }

    /// Forget the Format Painter formatting.
    pub fn clear_picked_format(&mut self) {
        self.painter = None;
    }

    /// Apply the picked formatting to the selection (the word at the caret when
    /// collapsed); one undo step.
    pub fn apply_picked_format(&mut self) -> Result<Selection> {
        let Some(picked) = self.painter.clone() else {
            return Ok(self.selection);
        };
        if self.selection.is_collapsed() {
            let w = self.word_at(self.selection.focus);
            self.set_selection(w);
        }
        let sel = self.selection;
        let ranges = self.selected_ranges(sel);
        self.edit(|tx, sel| {
            for (id, s, e) in ranges {
                let (path, p, mut atoms) = tx.atoms(id)?;
                if s < e {
                    para::format(&mut atoms, s, e, &|r| {
                        let extra = r.link_extra.take();
                        let keep = (r.link.take(), r.ins.take(), r.del.take());
                        *r = picked.run.clone();
                        (r.link, r.ins, r.del) = keep;
                        r.link_extra = extra;
                    });
                }
                let mut q = para::with_atoms(&p, atoms);
                if let Some(pp) = &picked.para {
                    q.props = ParaProps {
                        unknown: q.props.unknown.clone(),
                        mark_ins: q.props.mark_ins.clone(),
                        mark_del: q.props.mark_del.clone(),
                        change: q.props.change.clone(),
                        ..pp.clone()
                    };
                }
                tx.replace_para(&path, q)?;
            }
            Ok(sel)
        })
    }

    // -------------------------------------------------------------- paste special

    /// Paste with a Paste Special mode (`internal` wins over `html` over `text` for
    /// `Keep` and `Merge`).
    pub fn paste_with(
        &mut self,
        mode: PasteMode,
        internal: Option<&str>,
        html_src: Option<&str>,
        text: Option<&str>,
    ) -> Result<Selection> {
        let internal = internal.filter(|s| !s.is_empty());
        let html_src = html_src.filter(|s| !s.is_empty());
        if mode == PasteMode::Link {
            return self.paste_link(text.unwrap_or(""));
        }
        if mode == PasteMode::Text {
            let t = match (text.filter(|t| !t.is_empty()), html_src, internal) {
                (Some(t), _, _) => t.to_owned(),
                (None, Some(h), _) => html::from_html(h).plain_text(),
                (None, None, Some(j)) => blocks_plain(&crate::paste::clip_blocks(j)?),
                _ => String::new(),
            };
            return self.paste_text(&t);
        }
        match (internal, html_src) {
            // Our own copy, with what it needs.
            (Some(j), _) => {
                let depth = self.undo.len();
                let sel = self.paste_clip(j, Some(mode))?;
                self.link_paste_to_cut(j, depth)?;
                Ok(sel)
            }
            // What a page declares is direct formatting: it is kept with the styles here.
            (None, Some(h)) => {
                let merge = (mode == PasteMode::Merge).then_some(mode);
                self.paste_content(self.clip_of_page(&html::from_html(h)), merge)
            }
            (None, None) => self.paste_text(text.unwrap_or("")),
        }
    }

    /// Paste `blocks`; with `merge` their text takes the destination's formatting and keeps its
    /// emphasis (§17.3.2.1 b, i, u, strike, vertAlign). Tables stay tables.
    pub(crate) fn paste_as(
        &mut self,
        mut blocks: Vec<Block>,
        merge: bool,
        how: crate::clip_cells::How,
    ) -> Result<Selection> {
        if !merge {
            return self.paste_blocks_inner(blocks, false, how);
        }
        let dest = self.caret_direct_props();
        let doc = &self.doc;
        crate::clip::each_paragraph(&mut blocks, false, &mut |p, in_table| {
            let atoms: Vec<Atom> = para::flatten(p)
                .into_iter()
                .map(|(r, c)| {
                    let src = effective_run(doc, p, &r);
                    let mut n = dest.clone();
                    n.bold = src.bold.filter(|b| *b).or(n.bold);
                    n.italic = src.italic.filter(|b| *b).or(n.italic);
                    n.underline = src
                        .underline
                        .filter(|u| *u != Underline::None)
                        .or(n.underline);
                    n.strike = src.strike.filter(|b| *b).or(n.strike);
                    n.vert_align = src
                        .vert_align
                        .filter(|v| *v != VertAlign::Baseline)
                        .or(n.vert_align);
                    // What was deleted stays deleted: it is not pasted.
                    n.del = r.del;
                    // A note mark looks like one.
                    if matches!(c, RunContent::FootnoteRef(_) | RunContent::EndnoteRef(_)) {
                        n.style = r.style;
                        n.vert_align = r.vert_align;
                    }
                    (n, c)
                })
                .collect();
            // Lists stay lists (§17.3.1.19 numPr) when the destination knows them.
            let num = p
                .props
                .num
                .filter(|n| doc.numbering.nums.iter().any(|x| x.id == n.num_id));
            // The paragraphs of a table keep their alignment and spacing in the cells.
            let base = if in_table {
                p.props.clone()
            } else {
                ParaProps::default()
            };
            *p = Paragraph::new(ParaProps { num, ..base }, para::rebuild(atoms));
        });
        self.paste_blocks_inner(blocks, true, how)
    }
}

/// Plain text of blocks (paragraphs joined by `\n`).
fn blocks_plain(blocks: &[Block]) -> String {
    crate::clip::plain(blocks)
}
