//! Header/footer editing (ECMA-376 Part 1, §17.10).
//!
//! Double-clicking the header or footer area of a page opens that page's
//! header/footer variant (§17.10.5: first page with `titlePg`, even pages with
//! `evenAndOddHeaders`, else default) in a *story session*: a [`bo_edit::Session`]
//! over a one-section document holding only the header/footer blocks, laid out
//! with the section's text width so its lines line up with the header drawn on
//! the page. Every change is mirrored into the main document without history
//! (live display); closing the header records one undoable change in the main
//! session.

use crate::edit::{Command, EditResult};
use crate::nav::{self, Motion, SelRect};
use crate::{Engine, EngineError, Result};
use bo_edit::section::{effective_hf, HfVariant};
use bo_edit::{Pos, Selection, Session};
use bo_layout::{LayoutDocument, LineSource, PageItem};
use bo_model::{Block, Document, PageSetup, Paragraph, Section, Twips};
use serde::Serialize;

/// The open header/footer editor.
pub(crate) struct HfEdit {
    /// Section of the page the header/footer is edited on.
    pub section: usize,
    /// Section whose header/footer is changed: `section` itself, or the one it is
    /// linked to (§17.10.5 "link to previous").
    pub target: usize,
    pub header: bool,
    pub variant: HfVariant,
    /// Page the header/footer is edited on.
    pub page: usize,
    pub sub: Session,
    /// The page with nothing but this header or footer on it.
    pub layout: LayoutDocument,
    /// The variant's own content before editing (`None` = not defined).
    original: Option<Vec<Block>>,
    version: u64,
}

/// Header/footer editing state reported to hosts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryState {
    /// `header` or `footer`.
    pub kind: &'static str,
    /// 0-based section index.
    pub section: usize,
    /// Which header/footer of the section (default, first, even).
    pub variant: HfVariant,
    /// 0-based page the header/footer is edited on.
    pub page: usize,
    /// The section has a different first page (§17.10.6 `titlePg`).
    pub title_page: bool,
    /// The document has different odd and even pages (§17.15.1.35).
    pub even_and_odd: bool,
    /// Linked to the previous section's header/footer (§17.10.5).
    pub linked: bool,
    /// The section has a previous section to link to.
    pub can_link: bool,
    /// Id of the footnote/endnote being edited (`kind` footnote/endnote).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<i32>,
    /// Objects of the headers and footers that stand beside the text of the document, on the
    /// pages near this one: views that fade the text leave them as they are.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<SelRect>,
    /// Heights of the header and of the footer area of its page (points): the margins, or more
    /// where the header or footer is taller and pushes the text away.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub areas: Option<(f32, f32)>,
    /// The text of one of its shapes or text boxes is being edited.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_box: bool,
}

/// Pages on each side of the edited one whose [`StoryState::objects`] are reported.
const OBJECT_PAGES: usize = 20;

/// Height (twips) of the scratch page the story is laid out on.
const STORY_PAGE: i32 = 31_680;

fn story_doc(main: &Document, si: usize, blocks: Vec<Block>, top: Twips) -> Document {
    let page = main.sections.get(si).map(|s| s.page).unwrap_or_default();
    let sec = Section {
        page: PageSetup {
            height: Twips(STORY_PAGE),
            margin_top: top,
            margin_bottom: Twips(0),
            header: Twips(0),
            footer: Twips(0),
            ..page
        },
        ..Section::new(blocks)
    };
    Document {
        sections: vec![sec],
        default_run: main.default_run.clone(),
        default_para: main.default_para.clone(),
        styles: main.styles.clone(),
        numbering: main.numbering.clone(),
        media: main.media.clone(),
        default_tab_stop: main.default_tab_stop,
        theme_fonts: main.theme_fonts.clone(),
        // Text flows around the objects of the story as it does on the page.
        compat_mode: main.compat_mode,
        ..Document::default()
    }
}

/// The header or footer shown for `variant` in section `si`, as its editor lays it out.
pub(crate) fn shown_story(
    main: &Document,
    si: usize,
    header: bool,
    variant: HfVariant,
) -> Option<Document> {
    let blocks = effective_hf(main, si, header, variant)?;
    Some(story_doc(main, si, blocks, story_top(main, si, header)))
}

/// Where the story starts on its scratch page.
fn story_top(main: &Document, si: usize, header: bool) -> Twips {
    match main.sections.get(si) {
        Some(s) if header => s.page.header,
        _ => Twips(0),
    }
}

/// The document takes over the parts, styles and lists a paste added in story session `sub`.
pub(crate) fn take_story(s: &mut Session, sub: &Session) -> Result<()> {
    s.take_story(sub.doc())
        .map_err(|e| EngineError::BadCommand(e.to_string()))
}

/// Blocks of the story document.
fn story_blocks(s: &Session) -> Vec<Block> {
    s.doc()
        .sections
        .first()
        .map(|s| s.blocks.clone())
        .unwrap_or_default()
}

/// Redo goes on with the steps of the document: the open story has none and was not changed.
pub(crate) fn redo_past(sub: &Session, main: &Session) -> bool {
    !sub.can_redo() && !sub.can_undo() && main.can_redo()
}

/// Texts of the paragraphs of a story.
fn para_texts(doc: &Document) -> Vec<String> {
    bo_model::index::body_paragraphs(doc)
        .iter()
        .filter_map(|p| bo_model::index::para_at(doc, p))
        .map(bo_model::index::para_index_text)
        .collect()
}

/// The end of what differs in `new`: where the caret goes after a step.
fn changed_at(old: &[String], new: &[String]) -> bo_edit::Pos {
    let last = new.len().saturating_sub(1);
    let para = (0..new.len())
        .find(|&i| old.get(i) != Some(&new[i]))
        .unwrap_or(last);
    let text = new.get(para).map_or("", String::as_str);
    let same = old.get(para).map_or(0, |o| {
        (o.bytes().rev())
            .zip(text.bytes().rev())
            .take_while(|(a, b)| a == b)
            .count()
    });
    let same = if old.get(para).map(String::as_str) == Some(text) {
        0
    } else {
        same
    };
    bo_edit::Pos::new(para, text.len() - same)
}

/// Steps of a story kept one by one when it closes; what came before joins the first.
const STORY_STEPS: usize = 200;

/// The contents of the story after each of its steps, the last one as it is now, and after each
/// step that was undone, the next one to redo first. `sub` is left in another state.
fn story_states(sub: &mut Session) -> (Vec<Vec<Block>>, Vec<Vec<Block>>) {
    let now = sub.history_len();
    let mut undone = Vec::new();
    while sub.redo() {
        undone.push(story_blocks(sub));
    }
    undone.truncate(STORY_STEPS);
    while sub.history_len() > now && sub.undo() {}
    let mut done = Vec::new();
    while done.len() < STORY_STEPS && sub.can_undo() {
        done.push(story_blocks(sub));
        if !sub.undo() {
            break;
        }
    }
    done.reverse();
    done.dedup();
    (done, undone)
}

impl Engine {
    /// Variant of the header/footer shown on page `pi` (§17.10.5, §17.10.6).
    pub(crate) fn variant_of(&self, pi: usize) -> Option<(usize, HfVariant)> {
        let layout = self.layout()?;
        let doc = self.session.as_ref()?.doc();
        let page = layout.pages.get(pi)?;
        let si = page.section.min(doc.sections.len().saturating_sub(1));
        let sec = doc.sections.get(si)?;
        let first = layout.pages.iter().position(|p| p.section == page.section) == Some(pi);
        let v = if sec.title_page && first {
            HfVariant::First
        } else if doc.even_and_odd_headers && page.number % 2 == 0 {
            HfVariant::Even
        } else {
            HfVariant::Default
        };
        Some((si, v))
    }

    /// `Some(true)` = header area, `Some(false)` = footer area of page `pi` at `y`.
    pub(crate) fn hf_zone(&self, pi: usize, y: f32) -> Option<bool> {
        let height = self.layout()?.pages.get(pi)?.height;
        let (top, bottom) = self.hf_areas(pi)?;
        if y < top {
            Some(true)
        } else if y > height - bottom {
            Some(false)
        } else {
            None
        }
    }

    /// Heights of the header and of the footer area of page `pi`: at least the margins; a
    /// taller header or footer takes the room it needs.
    pub(crate) fn hf_areas(&self, pi: usize) -> Option<(f32, f32)> {
        let page = self.layout()?.pages.get(pi)?;
        let setup = self
            .session
            .as_ref()?
            .doc()
            .sections
            .get(page.section)?
            .page;
        let mut top = setup.margin_top.to_pt();
        let mut bottom = setup.margin_bottom.to_pt();
        let lines = page.lines.iter();
        for l in lines.filter(|l| l.source == LineSource::Other && l.rotation.is_none()) {
            if l.top + l.height / 2.0 < page.height / 2.0 {
                top = top.max(l.top + l.height);
            } else {
                bottom = bottom.max(page.height - l.top);
            }
        }
        Some((top, bottom))
    }

    /// Open the header (`header`) or footer of page `pi` for editing.
    pub fn open_header_footer(&mut self, pi: usize, header: bool) -> Result<()> {
        self.close_header_footer()?;
        let (si, variant) = self.variant_of(pi).ok_or(EngineError::NoDocument)?;
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        let doc = s.doc();
        let target = bo_edit::section::hf_source(doc, si, header, variant);
        let set = if header {
            &doc.sections[target].headers
        } else {
            &doc.sections[target].footers
        };
        let original = bo_edit::section::hf_slot(set, variant).cloned();
        let mut blocks = effective_hf(doc, si, header, variant).unwrap_or_default();
        if !blocks.iter().any(|b| matches!(b, Block::Paragraph(_))) {
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        let top = story_top(doc, si, header);
        let mut sub = Session::new(story_doc(doc, si, blocks, top));
        sub.set_author(s.author());
        sub.set_story_of(s);
        sync_tracking(&mut sub, s);
        let mut hf = HfEdit {
            section: si,
            target,
            header,
            variant,
            page: pi,
            sub,
            layout: LayoutDocument::default(),
            original,
            version: u64::MAX,
        };
        self.hf_layout(&mut hf)?;
        self.hf = Some(Box::new(hf));
        Ok(())
    }

    /// Lay the story out and place it on the page.
    fn hf_layout(&mut self, hf: &mut HfEdit) -> Result<()> {
        let main = self.session.take().ok_or(EngineError::NoDocument)?;
        let pages = std::mem::take(&mut self.layout);
        let at = (hf.page, hf.header);
        let laid = self.story_layout(main.doc(), hf.sub.doc(), pages.document(), at);
        self.layout = pages;
        self.session = Some(main);
        hf.layout = laid?;
        hf.version = hf.sub.version();
        Ok(())
    }

    /// Show what changed in the header or footer `hf` in the document; the pages to draw again.
    pub(crate) fn mirror_header(&mut self, hf: &mut HfEdit) -> Result<Vec<usize>> {
        if hf.sub.version() == hf.version {
            return Ok(Vec::new());
        }
        let blocks = story_blocks(&hf.sub);
        if let Some(s) = self.session.as_mut() {
            take_story(s, &hf.sub)?;
            s.preview_header_footer(hf.target, hf.header, hf.variant, Some(blocks));
        }
        let dirty = self.relayout()?;
        self.hf_layout(hf)?;
        Ok(dirty)
    }

    /// How far down page `page` moves a header / footer laid out on its own: main page y =
    /// story y + this.
    pub(crate) fn story_shift(
        &self,
        layout: &LayoutDocument,
        section: usize,
        header: bool,
        page: usize,
    ) -> f32 {
        let sub_top = layout
            .pages
            .first()
            .and_then(|p| p.lines.first())
            .map(|l| l.top);
        let sub_bottom = layout
            .pages
            .first()
            .and_then(|p| p.lines.iter().map(|l| l.top + l.height).reduce(f32::max))
            .unwrap_or(0.0);
        let Some(doc) = self.session.as_ref().map(Session::doc) else {
            return 0.0;
        };
        let setup = doc
            .sections
            .get(section)
            .map(|s| s.page)
            .unwrap_or_default();
        // Align with the lines drawn on the page when there are any.
        let main_top = self.layout().and_then(|l| l.pages.get(page)).and_then(|p| {
            let (mt, mb) = (
                setup.margin_top.to_pt(),
                p.height - setup.margin_bottom.to_pt(),
            );
            p.lines
                .iter()
                .filter(|l| l.source == LineSource::Other)
                .find(|l| {
                    if header {
                        l.top < mt
                    } else {
                        l.top >= mb - 0.5
                    }
                })
                .map(|l| l.top)
        });
        match (main_top, sub_top) {
            (Some(m), Some(s)) => m - s,
            _ if header => 0.0,
            _ => setup.height.to_pt() - setup.footer.to_pt() - sub_bottom,
        }
    }

    /// Close the header/footer editor, recording its change (one undo step).
    pub fn close_header_footer(&mut self) -> Result<bool> {
        self.close_story_box()?;
        let Some(mut hf) = self.hf.take() else {
            return Ok(false);
        };
        let blocks = story_blocks(&hf.sub);
        let (done, undone) = story_states(&mut hf.sub);
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        // Back to the state before editing, then the real (undoable) change.
        s.preview_header_footer(hf.target, hf.header, hf.variant, hf.original.clone());
        let unchanged_default = hf.original.is_none()
            && effective_hf(s.doc(), hf.target, hf.header, hf.variant).as_ref() == Some(&blocks);
        let empty = blocks.iter().all(|b| match b {
            Block::Paragraph(p) => p.runs.is_empty(),
            _ => false,
        });
        let same = done.is_empty()
            || hf.original.as_ref() == Some(&blocks)
            || unchanged_default
            || (hf.original.is_none() && empty);
        let changed = !same;
        let bad = |e: bo_edit::EditError| EngineError::BadCommand(e.to_string());
        // The steps made in the header stay steps of the document.
        let mut steps = done.into_iter();
        if changed {
            s.set_header_footer(
                hf.target,
                hf.header,
                hf.variant,
                steps.next().unwrap_or(blocks),
            )
            .map_err(bad)?;
        } else {
            steps = Vec::new().into_iter();
        }
        s.end_story(changed);
        for b in steps {
            s.set_header_footer(hf.target, hf.header, hf.variant, b)
                .map_err(bad)?;
        }
        let back = s.history_len();
        for b in undone {
            s.set_header_footer(hf.target, hf.header, hf.variant, b)
                .map_err(bad)?;
        }
        while s.history_len() > back {
            s.undo();
        }
        self.relayout()?;
        Ok(true)
    }

    /// Objects of headers and footers beside the text around page `near`; one that stands behind
    /// text of the document, as a watermark does, is left out.
    fn header_objects(&self, near: usize) -> Vec<SelRect> {
        let Some(layout) = self.layout() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let first = near.saturating_sub(OBJECT_PAGES);
        for (pi, page) in (layout.pages.iter().enumerate())
            .skip(first)
            .take(near + OBJECT_PAGES + 1 - first)
        {
            for it in &page.items {
                let r = match it {
                    PageItem::Shape {
                        x,
                        y,
                        w,
                        h,
                        source: LineSource::TextBox { para, .. },
                        ..
                    } if *para == LineSource::NO_PARA => [*x, *y, *w, *h],
                    PageItem::Image {
                        x,
                        y,
                        w,
                        h,
                        body: false,
                        ..
                    } => [*x, *y, *w, *h],
                    _ => continue,
                };
                let beside = (page.lines.iter()).all(|l| {
                    let LineSource::Body(_) = l.source else {
                        return true;
                    };
                    let (Some(a), Some(b)) = (l.carets.first(), l.carets.last()) else {
                        return true;
                    };
                    b.1 <= a.1
                        || b.1 <= r[0]
                        || a.1 >= r[0] + r[2]
                        || l.top + l.height <= r[1]
                        || l.top >= r[1] + r[3]
                });
                if beside {
                    out.push(SelRect {
                        page: pi,
                        x: r[0],
                        y: r[1],
                        w: r[2],
                        h: r[3],
                    });
                }
            }
        }
        out
    }

    /// State of the open header/footer editor.
    pub(crate) fn story_state(&self) -> Option<StoryState> {
        let hf = self.hf.as_ref()?;
        let doc = self.session.as_ref()?.doc();
        Some(StoryState {
            kind: if hf.header { "header" } else { "footer" },
            section: hf.section,
            variant: hf.variant,
            page: hf.page,
            title_page: doc.sections.get(hf.section).is_some_and(|s| s.title_page),
            even_and_odd: doc.even_and_odd_headers,
            linked: bo_edit::section::hf_linked(doc, hf.section, hf.header, hf.variant),
            can_link: hf.section > 0,
            note: None,
            objects: self.header_objects(hf.page),
            areas: self.hf_areas(hf.page),
            text_box: false,
        })
    }

    /// Remove Header / Remove Footer: what page `page` shows there goes, on every page that has
    /// the same (one undo step). A section keeps an empty one: it would show the one of the
    /// section before (§17.10.5).
    pub(crate) fn remove_header_footer(&mut self, page: usize, header: bool) -> Result<EditResult> {
        self.close_header_footer()?;
        let mut error = None;
        if let (Some((si, v)), Some(s)) = (self.variant_of(page), self.session.as_mut()) {
            if effective_hf(s.doc(), si, header, v).is_some() {
                let at = bo_edit::section::hf_source(s.doc(), si, header, v);
                let empty = vec![Block::Paragraph(Paragraph::default())];
                error = (s.set_header_footer(at, header, v, empty).err()).map(|e| e.to_string());
            }
        }
        let dirty = self.relayout()?;
        let mut r = self.story_result(dirty, error)?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Undo and redo past the steps of the open header or footer: the steps of the document that
    /// were there before it was opened. One that changes a header or footer shows that one; for
    /// another the header closes and the step goes on in the text (`None`).
    fn step_past_header(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        let undo = matches!(cmd, Command::Undo);
        let (Some(hf), Some(s)) = (self.hf.as_ref(), self.session.as_ref()) else {
            return Ok(None);
        };
        let past = match cmd {
            Command::Undo => !hf.sub.can_undo() && s.can_undo(),
            Command::Redo => redo_past(&hf.sub, s),
            _ => false,
        };
        if !past {
            return Ok(None);
        }
        let (page, header) = (hf.page, hf.header);
        let before = para_texts(hf.sub.doc());
        self.close_header_footer()?;
        let Some(s) = self.session.as_mut() else {
            return Ok(None);
        };
        let Some(place) = s.header_step(undo) else {
            return Ok(None);
        };
        if undo {
            s.undo();
        } else {
            s.redo();
        }
        let dirty = self.relayout()?;
        let header = place.map_or(header, |p| p.1);
        let last = self.page_count().saturating_sub(1);
        let shows = |e: &Engine, pi: usize| {
            let (Some((si, v)), Some(s)) = (e.variant_of(pi), e.session.as_ref()) else {
                return false;
            };
            place.is_none_or(|(at, _)| bo_edit::section::hf_source(s.doc(), si, header, v) == at)
        };
        let page = page.min(last);
        let page = if shows(self, page) {
            page
        } else {
            (0..=last).find(|&pi| shows(self, pi)).unwrap_or(page)
        };
        self.open_header_footer(page, header)?;
        if let Some(hf) = self.hf.as_mut() {
            let at = changed_at(&before, &para_texts(hf.sub.doc()));
            let at = hf.sub.clamp(at);
            hf.sub.set_selection(bo_edit::Selection::caret(at));
        }
        self.story_result(dirty, None).map(Some)
    }

    /// Run `cmd` in the header/footer editor. Returns `None` when the command is not
    /// a story command (the editor is then closed and the command runs on the body).
    pub(crate) fn story_command(&mut self, cmd: &Command) -> Result<Option<EditResult>> {
        if let Command::Click {
            page, x, y, count, ..
        } = cmd
        {
            // Another page that shows the same header or footer: it is edited there now.
            let place = self.variant_of(*page);
            let moved = (self.hf.as_ref())
                .is_some_and(|h| h.page != *page && place == Some((h.section, h.variant)));
            if moved {
                self.close_story_box()?;
                if let Some(mut hf) = self.hf.take() {
                    hf.page = *page;
                    self.hf_layout(&mut hf)?;
                    self.hf = Some(hf);
                }
            }
            if let Some(r) = self.story_object_command(cmd)? {
                return Ok(Some(r));
            }
            // A click in the body closes the header/footer; one on an object of it, or of the
            // other one of this page, does not.
            if self.hf_zone(*page, *y).is_none() {
                let on = |r: &SelRect| {
                    r.page == *page
                        && (r.x..=r.x + r.w).contains(x)
                        && (r.y..=r.y + r.h).contains(y)
                };
                if *count == 1 && self.header_objects(*page).iter().any(on) {
                    if let Some(header) = self.hf.as_ref().map(|h| h.header) {
                        self.open_header_footer(*page, !header)?;
                        if let Some(r) = self.story_object_command(cmd)? {
                            return Ok(Some(r));
                        }
                        self.open_header_footer(*page, header)?;
                    }
                    return self.story_result(Vec::new(), None).map(Some);
                }
                self.close_header_footer()?;
                return Ok(None);
            }
            if let (Some(zone), Some(hf)) = (self.hf_zone(*page, *y), self.hf.as_ref()) {
                let target = self.variant_of(*page);
                if zone != hf.header || target != Some((hf.section, hf.variant)) {
                    if *count >= 2 {
                        self.open_header_footer(*page, zone)?;
                        return self.story_result(Vec::new(), None).map(Some);
                    }
                    self.close_header_footer()?;
                    return Ok(None);
                }
            }
        }
        if let Command::RemoveHeaderFooter { page, header } = cmd {
            let at = self.hf.as_ref().map(|h| (h.page, h.header));
            let done = self.remove_header_footer(*page, *header)?;
            if let Some((page, header)) = at {
                self.open_header_footer(page, header)?;
            }
            let mut r = self.story_result(done.dirty, done.error)?;
            r.collab = done.collab;
            return Ok(Some(r));
        }
        if let Command::SetHeaderOptions {
            title_page,
            even_and_odd,
        } = cmd
        {
            let (page, header) = self.hf.as_ref().map_or((0, true), |h| (h.page, h.header));
            self.close_header_footer()?;
            let si = self.variant_of(page).map_or(0, |v| v.0);
            if let Some(s) = self.session.as_mut() {
                s.set_header_options(si, *title_page, *even_and_odd)
                    .map_err(|e| EngineError::BadCommand(e.to_string()))?;
            }
            let dirty = self.relayout()?;
            self.open_header_footer(page.min(self.page_count().saturating_sub(1)), header)?;
            return self.story_result(dirty, None).map(Some);
        }
        // The page setup of the section whose header/footer is open, which stays open.
        if let (Command::SetPageSetup { setup, scope }, Some(h)) = (cmd, self.hf.as_ref()) {
            let (page, header, si) = (h.page, h.header, h.section);
            self.close_header_footer()?;
            if let Some(s) = self.session.as_mut() {
                s.set_page_setup_at(si, *setup, *scope)
                    .map_err(|e| EngineError::BadCommand(e.to_string()))?;
            }
            let dirty = self.relayout()?;
            self.open_header_footer(page.min(self.page_count().saturating_sub(1)), header)?;
            let mut r = self.story_result(dirty, None)?;
            r.collab = self.collab_after_edit();
            return Ok(Some(r));
        }
        if let Command::SetHeaderLink { linked } = cmd {
            let Some((page, header, si, v)) = self
                .hf
                .as_ref()
                .map(|h| (h.page, h.header, h.section, h.variant))
            else {
                return Ok(None);
            };
            self.close_header_footer()?;
            let mut error = None;
            if let Some(s) = self.session.as_mut() {
                if let Err(e) = s.set_header_link(si, header, v, *linked) {
                    error = Some(e.to_string());
                }
            }
            let dirty = self.relayout()?;
            self.open_header_footer(page.min(self.page_count().saturating_sub(1)), header)?;
            return self.story_result(dirty, error).map(Some);
        }
        if !matches!(cmd, Command::Click { .. }) {
            if let Some(r) = self.story_object_command(cmd)? {
                return Ok(Some(r));
            }
        }
        if let Some(r) = self.step_past_header(cmd)? {
            return Ok(Some(r));
        }
        let Some(mut hf) = self.hf.take() else {
            return Ok(None);
        };
        let mut error = None;
        let mut clip = None;
        let mut cur_page = hf.page;
        if let Some(s) = self.session.as_ref() {
            sync_tracking(&mut hf.sub, s);
        }
        // The ASK / FILLIN questions of the header / footer's fields (§17.16.5.4, §17.16.5.20).
        if let Command::FieldPrompts { selection } = cmd {
            let prompts = if *selection {
                hf.sub.selected_field_prompts()
            } else {
                hf.sub.field_prompts()
            };
            self.hf = Some(hf);
            let mut r = self.story_result(Vec::new(), None)?;
            r.field_prompts = Some(prompts);
            return Ok(Some(r));
        }
        let mut corrected = None;
        let res = typed_command(
            self.autocorrect.as_ref(),
            &mut corrected,
            &mut hf.sub,
            &hf.layout,
            (0.0, Some(hf.page)),
            cmd,
            &mut clip,
            &mut cur_page,
        );
        hf.page = cur_page;
        let handled = match res {
            Ok(h) => h,
            Err(e) => {
                error = Some(e.to_string());
                true
            }
        };
        if !handled {
            self.hf = Some(hf);
            self.close_header_footer()?;
            return Ok(None);
        }
        let dirty = self.mirror_header(&mut hf)?;
        self.hf = Some(hf);
        let mut r = self.story_result(dirty, error)?;
        r.corrected = corrected;
        r.clip = clip;
        r.pasted_other = self.hf.as_ref().is_some_and(|o| o.sub.take_pasted_other());
        r.left_out = (self.hf.as_ref()).and_then(|o| crate::edit::left_out(&o.sub));
        Ok(Some(r))
    }

    /// Edit result while the header/footer is open: its selection mapped onto the page.
    pub(crate) fn story_result(
        &self,
        dirty: Vec<usize>,
        error: Option<String>,
    ) -> Result<EditResult> {
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        if let Some(hf) = self.hf.as_ref() {
            let sel = hf.sub.selection();
            r.selection = sel;
            r.caret = nav::caret_rect(&hf.layout, sel.focus);
            r.rects = nav::shown_rects(&hf.layout, &hf.sub, sel);
            let section = self
                .session
                .as_ref()
                .map(|s| s.section_state_of(hf.section));
            *r.format = hf.sub.format_state();
            if let Some(s) = self.session.as_ref() {
                r.format.can_undo |= s.can_undo();
                r.format.can_redo |= redo_past(&hf.sub, s);
            }
            if let Some(section) = section {
                r.format.section = section;
            }
            r.format.table = None;
        }
        r.story = self.story_state();
        // The object is still selected: its frame may have changed.
        if r.drawing.is_none() {
            r.drawing = match self.hf {
                Some(_) => self.story_selected_object(),
                None => self.selected_drawing(),
            };
        }
        self.add_story_box(&mut r);
        Ok(r)
    }

    /// Pages of the laid out document (0 without one).
    pub fn page_count(&self) -> usize {
        self.layout().map_or(0, |l| l.pages.len())
    }
}

/// A header/footer, note or text box session records tracked changes like the main session
/// (ECMA-376 Part 1, §17.13.5 in header, footer and note parts): same mode, author
/// and clock, revision ids above every id of the document.
pub(crate) fn sync_tracking(sub: &mut Session, main: &Session) {
    if sub.track_changes() != main.track_changes() {
        sub.set_track_changes(main.track_changes());
    }
    sub.set_author(main.author());
    sub.set_clock(main.clock().map(str::to_owned));
    sub.set_local_clock(main.local_clock().map(str::to_owned));
    sub.set_revision_floor(bo_edit::revisions::max_id(main.doc()));
}

/// Run an editing command in a story session laid out as `layout`: story y = page y
/// − `dy`; hit tests use page `hit_page` (`None`: the clicked page). Returns `false`
/// for commands that are not story commands.
/// [`sub_command`], then AutoCorrect of what was typed (CORE-AUTOCORR-001), as in the main
/// text: after one typed character and after Enter, each its own undo step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn typed_command(
    autocorrect: Option<&bo_edit::AutoCorrectOptions>,
    corrected: &mut Option<bo_edit::autocorrect::Rule>,
    s: &mut Session,
    layout: &LayoutDocument,
    hit: (f32, Option<usize>),
    cmd: &Command,
    clip: &mut Option<crate::edit::ClipOut>,
    cur_page: &mut usize,
) -> bo_edit::Result<bool> {
    let paras = s.paragraph_count();
    let handled = sub_command(s, layout, hit, cmd, clip, cur_page)?;
    let Some(o) = autocorrect.filter(|_| handled) else {
        return Ok(handled);
    };
    match cmd {
        Command::InsertText { text } => {
            let mut cs = text.chars();
            if let (Some(c), None) = (cs.next(), cs.next()) {
                *corrected = s.autocorrect(o, c)?;
            }
        }
        // Only a real break (Enter in an empty list item ends the list).
        Command::SplitParagraph if s.paragraph_count() > paras => {
            *corrected = s.autocorrect_break(o)?;
        }
        _ => {}
    }
    Ok(handled)
}

fn sub_command(
    s: &mut Session,
    layout: &LayoutDocument,
    (dy, hit_page): (f32, Option<usize>),
    cmd: &Command,
    clip: &mut Option<crate::edit::ClipOut>,
    cur_page: &mut usize,
) -> bo_edit::Result<bool> {
    let sel = s.selection();
    match cmd {
        Command::State => {}
        Command::Click {
            page,
            x,
            y,
            extend,
            count,
        } => {
            *cur_page = *page;
            if let Some(p) = nav::hit_test(layout, hit_page.unwrap_or(*page), *x, *y - dy) {
                s.set_selection(match count {
                    2 => s.word_select_at(p),
                    3.. => s.paragraph_at(p),
                    _ if *extend => Selection {
                        anchor: sel.anchor,
                        focus: p,
                    },
                    _ => Selection::caret(p),
                });
            }
        }
        Command::DragTo { page, x, y, .. } => {
            if let Some(p) = nav::hit_test(layout, hit_page.unwrap_or(*page), *x, *y - dy) {
                s.set_selection(Selection {
                    anchor: sel.anchor,
                    focus: p,
                });
            }
        }
        // A header, note or text box is one screen: its lines, page by page.
        Command::MoveScreen { down, extend, .. } => {
            let motion = if *down {
                Motion::PageDown
            } else {
                Motion::PageUp
            };
            if let Some((to, _)) = nav::vertical(layout, sel.focus, motion, None) {
                s.set_selection(Selection {
                    anchor: if *extend { sel.anchor } else { to },
                    focus: to,
                });
            }
        }
        Command::Move { motion, extend } => {
            let from = sel.focus;
            let to = match motion {
                Motion::Left if !extend && !sel.is_collapsed() => sel.ordered().0,
                Motion::Right if !extend && !sel.is_collapsed() => sel.ordered().1,
                Motion::Left => s.char_step(from, false),
                Motion::Right => s.char_step(from, true),
                Motion::WordLeft => s.word_boundary(from, false),
                Motion::WordRight => s.word_boundary(from, true),
                Motion::ParaUp => s.paragraph_boundary(from, false),
                Motion::ParaDown => s.paragraph_boundary(from, true),
                Motion::DocStart => Pos::new(0, 0),
                Motion::DocEnd => {
                    let last = s.paragraph_count().saturating_sub(1);
                    Pos::new(last, s.para_text(last).map_or(0, |t| t.len()))
                }
                _ => match motion.table_end() {
                    Some(e) => s.table_end(from, e).unwrap_or(from),
                    None => nav::vertical(layout, from, *motion, None).map_or(from, |v| v.0),
                },
            };
            s.set_selection(if *extend {
                Selection {
                    anchor: sel.anchor,
                    focus: to,
                }
            } else {
                Selection::caret(to)
            });
        }
        Command::SetSelection { selection } => s.set_selection(*selection),
        Command::SelectAll => {
            s.select_all();
        }
        Command::InsertText { text } => {
            s.insert_text(text)?;
        }
        Command::Tab { .. } => {
            s.insert_text("\t")?;
        }
        Command::DeleteBackward => {
            s.delete_backward()?;
        }
        Command::DeleteForward => {
            s.delete_forward()?;
        }
        Command::DeleteWordBackward => {
            s.delete_word(false)?;
        }
        Command::DeleteWordForward => {
            s.delete_word(true)?;
        }
        Command::SetLink { target, display } => {
            s.set_link(target, display)?;
        }
        // A place in the document is a paragraph of the main text: not from here.
        Command::SetLinkWith(spec) if spec.heading.is_none() => {
            s.set_link_with(spec)?;
        }
        Command::ChangeCase { mode } => {
            s.change_case(*mode)?;
        }
        Command::SortParagraphs { descending } => {
            s.sort_paragraphs(*descending)?;
        }
        Command::SortParagraphsBy {
            descending,
            by,
            day_first,
        } => {
            s.sort_paragraphs_by(*descending, *by, *day_first)?;
        }
        Command::SortText(sort) => {
            s.sort_text(sort)?;
        }
        Command::SelectSentence { page, x, y } => {
            if let Some(p) = nav::hit_test(layout, hit_page.unwrap_or(*page), *x, *y - dy) {
                s.set_selection(s.sentence_at(p));
            }
        }
        Command::GrowSelection { step } => s.set_selection(s.grown_selection(*step)),
        Command::ToggleCharCode => {
            s.toggle_char_code()?;
        }
        Command::SplitParagraph => {
            s.split_paragraph()?;
        }
        Command::FormatText { format } => {
            s.format_text(format)?;
        }
        Command::FormatParagraph { format } => {
            s.format_paragraphs(format)?;
        }
        Command::ApplyStyle { id } => {
            s.apply_style(id)?;
        }
        Command::ClearFormatting => {
            s.clear_formatting()?;
        }
        Command::InsertAlignTab {
            align,
            indent,
            leader,
        } => {
            s.insert_align_tab(crate::edit::align_tab(*align, *indent, *leader))?;
        }
        Command::Enclose { text, shape, style } => {
            s.enclose(text, *shape, *style)?;
        }
        Command::InsertField { instr } => {
            s.insert_field(instr, "1")?;
            // The new field shows its result (an ASK / FILLIN its default answer).
            s.update_selected_fields(&mut |_| Vec::new(), std::collections::BTreeMap::new())?;
        }
        // Fields of headers, footers and notes: F9 (with the ASK / FILLIN answers), Shift+F9,
        // Ctrl+F9 and its code typed in place, as in the main text (§17.16).
        Command::UpdateFields {
            answers, selection, ..
        } => {
            if *selection {
                s.update_selected_fields(&mut |_| Vec::new(), answers.clone())?;
            } else {
                s.update_fields_answered(&mut |_| Vec::new(), answers.clone())?;
            }
        }
        Command::ToggleFieldCodes => {
            s.toggle_field_codes()?;
        }
        Command::InsertEmptyField => {
            s.insert_empty_field()?;
        }
        Command::SetFieldCode { instr } => {
            s.set_field_code(instr)?;
        }
        Command::Undo => {
            s.undo();
        }
        Command::Redo => {
            s.redo();
        }
        Command::Copy | Command::Cut => {
            let c = if matches!(cmd, Command::Cut) {
                s.cut()?
            } else {
                s.copy()
            };
            *clip = Some(c.into());
        }
        Command::Paste {
            internal,
            html,
            text,
            mode,
        } => {
            s.paste_with(
                mode.unwrap_or_default(),
                internal.as_deref(),
                html.as_deref(),
                text.as_deref(),
            )?;
        }
        Command::PickFormat => {
            s.pick_format();
        }
        Command::ApplyFormat => {
            s.apply_picked_format()?;
        }
        Command::CancelFormat => s.clear_picked_format(),
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::edit::{Command, EditResult};
    use crate::Engine;

    fn run(e: &mut Engine, json: &str) -> EditResult {
        e.command(serde_json::from_str::<Command>(json).unwrap())
            .unwrap()
    }

    // Header & Footer > Header from Top: the section whose header is open, not the one the
    // caret of the body is in, and the header stays open.
    #[test]
    fn page_setup_with_a_header_open_changes_its_section_and_keeps_it_open() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        run(&mut e, r#"{"cmd":"move","motion":"docEnd","extend":false}"#);
        run(&mut e, r#"{"cmd":"insertSectionBreak","kind":"nextPage"}"#);
        // The caret is in the second section.
        let r = run(
            &mut e,
            r#"{"cmd":"editHeaderFooter","page":0,"header":true}"#,
        );
        assert_eq!(r.format.section.index, 0);
        let second = e.session.as_ref().unwrap().section_state_of(1).header;
        let r = run(
            &mut e,
            r#"{"cmd":"setPageSetup","scope":"section","setup":{"width":11906,"height":16838,
                "marginTop":1440,"marginBottom":1440,"marginLeft":1440,"marginRight":1440,
                "header":1152,"footer":708,"columns":1,"columnSpace":708}}"#,
        );
        let story = r.story.unwrap();
        assert_eq!((story.section, story.page), (0, 0));
        assert_eq!((r.format.section.index, r.format.section.header), (0, 1152));
        let s = e.session.as_ref().unwrap();
        assert_eq!(s.section_state_of(1).header, second);
    }

    const HEADER: &str = r#"{"cmd":"editHeaderFooter","page":0,"header":true}"#;
    const UNDO: &str = r#"{"cmd":"undo"}"#;
    const REDO: &str = r#"{"cmd":"redo"}"#;

    fn typed(e: &mut Engine, text: &str) -> EditResult {
        run(e, &format!(r#"{{"cmd":"insertText","text":"{text}"}}"#))
    }

    fn header_text(e: &Engine) -> String {
        let d = e.session.as_ref().unwrap().doc();
        (d.sections[0].headers.default.iter().flatten())
            .map(|b| match b {
                bo_model::Block::Paragraph(p) => p.plain_text(),
                _ => String::new(),
            })
            .collect()
    }

    // A page number put into the header is taken back while the header is open, and comes again.
    #[test]
    fn what_was_put_into_the_header_is_undone_with_the_header_open() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        let list = e.building_blocks();
        let number = list.iter().find(|b| b.gallery == "pgNumT").unwrap();
        let cmd = format!(
            r#"{{"cmd":"insertBuildingBlock","key":"{}","page":0}}"#,
            number.key
        );
        let v = serde_json::from_str(&cmd).unwrap();
        e.doc_block_command(crate::blocks::BlockCommand::parse(&v).unwrap())
            .unwrap();
        let r = run(&mut e, HEADER);
        assert!(r.format.can_undo && !r.format.can_redo);
        let r = run(&mut e, UNDO);
        assert_eq!(r.story.unwrap().kind, "header");
        assert!(!r.format.can_undo && r.format.can_redo);
        assert!(e.session.as_ref().unwrap().doc().sections[0]
            .headers
            .default
            .is_none());
        let r = run(&mut e, REDO);
        assert_eq!(r.story.unwrap().kind, "header");
        assert!(r.format.can_undo && !r.format.can_redo);
        assert!(e.session.as_ref().unwrap().doc().sections[0]
            .headers
            .default
            .is_some());
    }

    // Every step made in the header stays one after it was closed; a step of the text closes it.
    #[test]
    fn the_steps_of_a_header_stay_after_it_is_closed() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        typed(&mut e, "Body ");
        run(&mut e, HEADER);
        typed(&mut e, "First");
        run(&mut e, r#"{"cmd":"splitParagraph"}"#);
        typed(&mut e, "Second");
        run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
        assert_eq!(header_text(&e), "FirstSecond");
        run(&mut e, HEADER);
        let r = run(&mut e, UNDO);
        assert_eq!(header_text(&e), "First");
        // The caret stands where the text went.
        assert_eq!((r.selection.focus.para, r.selection.focus.offset), (1, 0));
        run(&mut e, UNDO);
        run(&mut e, UNDO);
        assert_eq!(header_text(&e), "");
        let r = run(&mut e, UNDO);
        assert!(r.story.is_none() && !r.format.can_undo);
        for _ in 0..4 {
            run(&mut e, REDO);
        }
        assert_eq!(header_text(&e), "FirstSecond");
    }

    // A step undone in the header can be redone after the undo went on past the header.
    #[test]
    fn redo_comes_back_into_the_header() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        typed(&mut e, "Body ");
        run(&mut e, HEADER);
        typed(&mut e, "First");
        run(&mut e, UNDO);
        run(&mut e, UNDO);
        assert!(!e.session.as_ref().unwrap().can_undo());
        run(&mut e, REDO);
        let r = run(&mut e, REDO);
        assert_eq!(header_text(&e), "First");
        assert!(!r.format.can_redo);
    }

    // Opened and closed without a change: no step.
    #[test]
    fn looking_at_a_header_is_no_step() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        run(&mut e, HEADER);
        let r = run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
        assert!(!r.format.can_undo && !r.format.can_redo);
    }

    // An inserted footnote is taken back at once, from inside the note.
    #[test]
    fn a_new_footnote_is_undone_from_inside_it() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        let r = run(&mut e, r#"{"cmd":"insertNote","endnote":false}"#);
        assert_eq!(r.story.unwrap().kind, "footnote");
        assert!(r.format.can_undo);
        let r = run(&mut e, UNDO);
        assert!(r.story.is_none());
        assert!(e.session.as_ref().unwrap().doc().footnotes.is_empty());
    }

    // The number in the margin belongs to the header: the view that fades the text leaves it, and
    // a click on it does not close the header.
    #[test]
    fn an_object_of_the_header_beside_the_text_is_reported() {
        let mut e = Engine::with_bundled_fonts();
        e.load(crate::plain_text_document("one"), "t.docx").unwrap();
        let r = run(&mut e, HEADER);
        assert_eq!(r.story.unwrap().objects.len(), 0);
        let list = e.building_blocks();
        let number = (list.iter()).find(|b| b.gallery == "pgNumMargins").unwrap();
        let cmd = format!(
            r#"{{"cmd":"insertBuildingBlock","key":"{}","page":0}}"#,
            number.key
        );
        let v = serde_json::from_str(&cmd).unwrap();
        e.doc_block_command(crate::blocks::BlockCommand::parse(&v).unwrap())
            .unwrap();
        let r = run(&mut e, HEADER);
        let story = r.story.unwrap();
        assert_eq!(story.objects.len(), 1);
        let o = story.objects[0];
        assert!(o.page == 0 && o.y > 200.0 && o.w > 10.0 && o.h > 10.0);
        let (x, y) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
        let click = |x: f32, y: f32| {
            format!(r#"{{"cmd":"click","page":0,"x":{x},"y":{y},"extend":false,"count":1}}"#)
        };
        assert!(run(&mut e, &click(x, y)).story.is_some());
        assert!(run(&mut e, &click(300.0, 500.0)).story.is_none());
    }
}
