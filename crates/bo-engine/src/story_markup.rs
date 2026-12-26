//! Change bars and balloons of tracked changes outside the main text (DOC-REVIEW-001): headers
//! and footers (ECMA-376 Part 1, §17.10) and footnotes / endnotes (§17.11).
//!
//! [`bo_layout::page_markup_doc`] places the marks of the main text. The lines of a note carry
//! their note and paragraph, so its marks are placed from the page itself. The lines of a header
//! or footer do not: it is laid out once more on its own, as its editor does, and moved onto the
//! lines drawn on each page that shows it.

use crate::Engine;
use bo_edit::revisions::StoryRef;
use bo_edit::{RevisionItem, Session};
use bo_layout::{Balloon, ChangeBar, LayoutDocument, Line, LineSource, Mark, MarkKind};
use bo_layout::{MarkupStyle, PageMarkup};
use std::collections::HashMap;

/// A mark and the header, footer or note it is in.
pub(crate) type StoryMark = (StoryRef, Mark);

/// A line of a story on a page: its paragraph in the story and how far down it is moved.
struct Placed<'a> {
    para: u32,
    line: &'a Line,
    dy: f32,
}

fn meets(m: &Mark, p: &Placed<'_>) -> bool {
    m.start <= (p.para, p.line.end) && m.end.max(m.start) >= (p.para, p.line.start)
}

fn caret_x(l: &Line, o: u32) -> f32 {
    l.carets
        .iter()
        .take_while(|c| c.0 <= o)
        .last()
        .or(l.carets.first())
        .map_or(0.0, |c| c.1)
}

/// The bars and balloons of `marks` on `lines`, the lines one page shows of their story.
fn place(
    marks: &[&Mark],
    lines: &[Placed<'_>],
    style: &MarkupStyle,
    (page_width, bar_x): (f32, f32),
    out: &mut PageMarkup,
) {
    if let Some(color) = style.bar_color {
        let mut spans: Vec<(f32, f32)> = lines
            .iter()
            .filter(|l| marks.iter().any(|m| meets(m, l)))
            .map(|l| {
                let top = l.line.top + l.dy;
                (top, top + l.line.height)
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for (t, b) in spans {
            match merged.last_mut() {
                Some(m) if t <= m.1 + 2.0 => m.1 = m.1.max(b),
                _ => merged.push((t, b)),
            }
        }
        out.bars
            .extend(merged.into_iter().map(|(top, bottom)| ChangeBar {
                x: bar_x,
                top,
                bottom,
                color: hex(color),
            }));
    }
    if style.area_width <= 0.0 {
        return;
    }
    for m in marks.iter().filter(|m| m.balloon) {
        let of_para = || lines.iter().filter(|l| l.para == m.start.0);
        // A note that runs on over two pages has its balloon where the change starts.
        let Some(at) = of_para().find(|l| l.line.start <= m.start.1 && m.start.1 <= l.line.end)
        else {
            continue;
        };
        let w = (style.area_width - 16.0).max(24.0);
        out.balloons.push(Balloon {
            id: m.id,
            kind: m.kind,
            author: m.author.clone(),
            date: m.date.clone(),
            text: m.text.clone(),
            done: m.done,
            color: hex(m
                .color
                .unwrap_or_else(|| bo_layout::author_color(&m.author))),
            x: page_width + 10.0,
            y: 0.0,
            w,
            h: bo_layout::balloon_height(&m.text, w),
            anchor_x: caret_x(at.line, m.start.1),
            anchor_y: at.line.baseline + at.dy + 2.0,
            icon: false,
            rise: 8.0,
        });
    }
}

fn hex(c: bo_model::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

impl Engine {
    /// The marks of the changes outside the main text.
    pub(crate) fn story_marks(&self, revisions: &[RevisionItem]) -> Vec<StoryMark> {
        revisions
            .iter()
            .filter_map(|r| Some((r.story?, self.markup.revision_mark(r)?)))
            .filter(|(_, m)| m.kind != MarkKind::Comment)
            .collect()
    }

    /// Add the markup of `marks` to the pages showing their stories.
    pub(crate) fn add_story_markup(
        &mut self,
        pages: &mut Vec<PageMarkup>,
        marks: &[StoryMark],
        style: &MarkupStyle,
    ) {
        if marks.is_empty() {
            return;
        }
        let n = self.layout.document().pages.len();
        pages.resize_with(n, || PageMarkup {
            width: style.area_width,
            ..PageMarkup::default()
        });
        let Some(edges) = self
            .document()
            .map(|d| bo_layout::text_edges(d, self.layout.document()))
        else {
            return;
        };
        // Headers and footers laid out on their own, by story and section shown in.
        let mut own: HashMap<(StoryRef, usize), Option<LayoutDocument>> = HashMap::new();
        for (pi, out) in pages.iter_mut().enumerate() {
            let before = (out.bars.len(), out.balloons.len());
            let width = self.layout.document().pages[pi].width;
            let (l, r) = edges.get(pi).copied().unwrap_or((72.0, width - 72.0));
            let at = (
                width,
                bo_layout::change_bar_x(width, l, r, style.bars_right),
            );
            for header in [true, false] {
                let Some((si, variant)) = self.variant_of(pi) else {
                    continue;
                };
                let Some(section) = self
                    .document()
                    .map(|d| bo_edit::section::hf_source(d, si, header, variant))
                else {
                    continue;
                };
                let story = if header {
                    StoryRef::Header { section, variant }
                } else {
                    StoryRef::Footer { section, variant }
                };
                let of: Vec<&Mark> = marks
                    .iter()
                    .filter(|m| m.0 == story)
                    .map(|m| &m.1)
                    .collect();
                if of.is_empty() {
                    continue;
                }
                let layout = own
                    .entry((story, si))
                    .or_insert_with(|| self.layout_story(si, header, variant));
                let Some(layout) = layout else { continue };
                let dy = self.story_shift(layout, si, header, pi);
                let lines: Vec<Placed<'_>> = layout
                    .pages
                    .iter()
                    .flat_map(|p| &p.lines)
                    .filter_map(|line| match line.source {
                        LineSource::Body(para) => Some(Placed { para, line, dy }),
                        _ => None,
                    })
                    .collect();
                place(&of, &lines, style, at, out);
            }
            let mut notes: HashMap<StoryRef, Vec<Placed<'_>>> = HashMap::new();
            for line in &self.layout.document().pages[pi].lines {
                if let LineSource::Note { endnote, id, para } = line.source {
                    let story = if endnote {
                        StoryRef::Endnote { id }
                    } else {
                        StoryRef::Footnote { id }
                    };
                    let line = Placed {
                        para,
                        line,
                        dy: 0.0,
                    };
                    notes.entry(story).or_default().push(line);
                }
            }
            for (story, lines) in &notes {
                let of: Vec<&Mark> = marks
                    .iter()
                    .filter(|m| m.0 == *story)
                    .map(|m| &m.1)
                    .collect();
                if !of.is_empty() {
                    place(&of, lines, style, at, out);
                }
            }
            if (out.bars.len(), out.balloons.len()) == before {
                continue;
            }
            out.bars.sort_by(|a, b| a.top.total_cmp(&b.top));
            out.balloons.sort_by(|a, b| {
                a.anchor_y
                    .total_cmp(&b.anchor_y)
                    .then(a.anchor_x.total_cmp(&b.anchor_x))
            });
            let height = self.layout.document().pages[pi].height;
            bo_layout::stack_balloons(&mut out.balloons, height);
        }
    }

    /// The header or footer `variant` of section `si` laid out on its own.
    fn layout_story(
        &mut self,
        si: usize,
        header: bool,
        variant: bo_edit::section::HfVariant,
    ) -> Option<LayoutDocument> {
        let opts = self.options();
        let doc = self.session.as_ref().map(Session::doc)?;
        let story = crate::story::shown_story(doc, si, header, variant)?;
        bo_layout::layout_document_with(&story, &mut self.fonts, &mut self.cache, opts).ok()
    }
}

#[cfg(test)]
#[path = "story_markup_tests.rs"]
mod tests;
