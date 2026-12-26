//! Several text ranges selected at once in the main text (Ctrl+drag, Select All Text With
//! Similar Formatting). The last range is the ordinary selection of the session; the others are
//! kept here. What each command does with them was measured on the reference:
//!
//! - copy, cut, delete, paste, character and paragraph formatting, styles, clearing and change of
//!   case act on every range, as one undo step;
//! - typing, Enter and Backspace act on the last range only, and the others are let go;
//! - queries keep the ranges; every other command ends them and acts on the last one.
use crate::edit::{ClipOut, Command, EditResult};
use crate::{nav, Engine, EngineError};
use bo_edit::{find::FindFormat, CharFormat, ParaFormat, Pos, Selection};
use bo_model::Block;

/// The ranges besides the session's selection, valid while that selection and the document are
/// the ones they were made with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RangeSet {
    extra: Vec<Selection>,
    last: Selection,
    version: u64,
}

/// What a command does while several ranges are selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Acts on every range.
    All,
    /// Acts on the last range; the others are let go.
    Last,
    /// Keeps the ranges when it is a query, else like [`Rule::Last`].
    Other,
}

fn rule(cmd: &Command) -> Rule {
    match cmd {
        Command::Copy
        | Command::Cut
        | Command::DeleteForward
        | Command::DeleteWordForward
        | Command::Paste { .. }
        | Command::FormatText { .. }
        | Command::ChangeCase { .. }
        | Command::ClearFormatting
        | Command::ApplyStyle { .. }
        | Command::FormatParagraph { .. }
        | Command::MoveText { .. } => Rule::All,
        Command::InsertText { .. }
        | Command::SplitParagraph
        | Command::DeleteBackward
        | Command::DeleteWordBackward => Rule::Last,
        _ => Rule::Other,
    }
}

fn ordered(s: Selection) -> Selection {
    let (anchor, focus) = s.ordered();
    Selection { anchor, focus }
}

/// Document order, empty ranges dropped, overlapping ones joined.
fn normalised(ranges: impl IntoIterator<Item = Selection>) -> Vec<Selection> {
    let mut all: Vec<Selection> = ranges
        .into_iter()
        .filter(|s| !s.is_collapsed())
        .map(ordered)
        .collect();
    all.sort_by_key(|s| (s.anchor.para, s.anchor.offset));
    let mut out: Vec<Selection> = Vec::with_capacity(all.len());
    for s in all {
        match out.last_mut() {
            Some(l) if s.anchor < l.focus => {
                if l.focus < s.focus {
                    l.focus = s.focus;
                }
            }
            _ => out.push(s),
        }
    }
    out
}

/// The ranges as whole paragraphs: ranges that share a paragraph become one, so that a
/// paragraph is changed once.
fn by_paragraph(ranges: &[Selection]) -> Vec<Selection> {
    let mut out: Vec<Selection> = Vec::new();
    for s in ranges {
        match out.last_mut() {
            Some(l) if s.anchor.para <= l.focus.para => l.focus = s.focus,
            _ => out.push(*s),
        }
    }
    out
}

impl Engine {
    /// Run `f`, a command made of several steps, as one change for the co-authors: a step's own
    /// share is not taken on the way.
    pub(crate) fn as_one_change(
        &mut self,
        f: impl FnOnce(&mut Self) -> crate::Result<EditResult>,
    ) -> crate::Result<EditResult> {
        if self.collab_hold || self.collab.is_none() {
            return f(self);
        }
        self.collab_hold = true;
        let r = f(self);
        self.collab_hold = false;
        let mut r = r?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Every selected range in document order: one, or none for a caret, without a set.
    pub fn selected_ranges(&self) -> Vec<Selection> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        let last = s.selection();
        normalised(self.extra_ranges().into_iter().chain([last]))
    }

    /// The ranges besides the session's selection.
    pub(crate) fn extra_ranges(&self) -> Vec<Selection> {
        self.live_set().map(|r| r.extra.clone()).unwrap_or_default()
    }

    /// The set, unless the selection or the document changed since.
    fn live_set(&self) -> Option<&RangeSet> {
        let s = self.session.as_ref()?;
        self.ranges
            .as_ref()
            .filter(|r| r.last == s.selection() && r.version == s.version())
    }

    /// Keep `extra` besides the session's selection.
    pub(crate) fn keep_ranges(&mut self, extra: Vec<Selection>) {
        self.ranges = self.session.as_ref().and_then(|s| {
            (!extra.is_empty()).then(|| RangeSet {
                extra,
                last: s.selection(),
                version: s.version(),
            })
        });
    }

    /// Ranges, their commands, and the commands that act on several of them; `Err` gives the
    /// command back when it is an ordinary one.
    #[allow(clippy::result_large_err)]
    pub(crate) fn ranges_wrap(
        &mut self,
        cmd: Command,
        now: Option<i64>,
    ) -> Result<crate::Result<EditResult>, Command> {
        match cmd {
            Command::AddRange { page, x, y } => {
                self.block = None;
                let had = self.selected_ranges();
                self.ranges = None;
                let click = Command::Click {
                    page,
                    x,
                    y,
                    extend: false,
                    count: 1,
                };
                Ok(self.command_inner(click, now).map(|r| {
                    self.keep_ranges(had);
                    self.with_ranges(r)
                }))
            }
            Command::SelectRanges { ranges } => {
                self.block = None;
                Ok(self.select_ranges(&ranges, now))
            }
            Command::SelectSimilar => {
                self.block = None;
                let found = self.similar_text();
                Ok(self.select_ranges(&found, now))
            }
            Command::DragTo { .. } if self.live_set().is_some() => {
                let extra = self.ranges.take().map(|r| r.extra).unwrap_or_default();
                Ok(self.command_inner(cmd, now).map(|r| {
                    self.keep_ranges(extra);
                    self.with_ranges(r)
                }))
            }
            cmd if self.live_set().is_some() => {
                let all = self.selected_ranges();
                // A query between the press and the drag of a new range leaves the set alone.
                if all.len() < 2 && !matches!(rule(&cmd), Rule::Other) {
                    self.ranges = None;
                    return Err(cmd);
                }
                match rule(&cmd) {
                    Rule::All => Ok(self.as_one_change(|e| e.ranges_edit(&cmd, &all, now))),
                    Rule::Last => {
                        self.ranges = None;
                        Err(cmd)
                    }
                    Rule::Other => {
                        let set = self.ranges.take();
                        let r = self.block_wrap(cmd, now);
                        // Still the same selection and document: a query.
                        self.ranges = set;
                        if self.live_set().is_none() {
                            self.ranges = None;
                        }
                        Ok(r.map(|r| self.with_ranges(r)))
                    }
                }
            }
            cmd => {
                self.ranges = None;
                Err(cmd)
            }
        }
    }

    /// Adds the ranges and their rectangles to a result.
    pub(crate) fn with_ranges(&self, mut r: EditResult) -> EditResult {
        if self.live_set().is_some() {
            let all = self.selected_ranges();
            let layout = self.layout.document();
            r.rects = all
                .iter()
                .flat_map(|s| nav::selection_rects(layout, *s))
                .collect();
            r.text_ranges = all;
        }
        r
    }

    /// Selects `ranges` of the main text; the last one given is the one typing goes to.
    pub(crate) fn select_ranges(
        &mut self,
        ranges: &[Selection],
        now: Option<i64>,
    ) -> crate::Result<EditResult> {
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        let valid = |p: Pos| {
            s.para_text(p.para)
                .is_some_and(|t| t.is_char_boundary(p.offset))
        };
        let last = ranges
            .iter()
            .rfind(|r| !r.is_collapsed() && valid(r.anchor) && valid(r.focus))
            .copied();
        let mut all = normalised(
            ranges
                .iter()
                .filter(|r| valid(r.anchor) && valid(r.focus))
                .copied(),
        );
        self.ranges = None;
        let Some(last) = last.map(ordered) else {
            return self.command_inner(Command::State, now);
        };
        // The last one, or what it was joined to.
        let at = all
            .iter()
            .position(|r| last.anchor >= r.anchor && r.focus >= last.focus)
            .unwrap_or(0);
        let selection = all.remove(at);
        let r = self.command_inner(Command::SetSelection { selection }, now)?;
        self.keep_ranges(all);
        Ok(self.with_ranges(r))
    }

    /// The text formatted like the text at the selection: same paragraph style, font, size,
    /// colour and character attributes.
    fn similar_text(&self) -> Vec<Selection> {
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        let f = s.format_state();
        let fmt = FindFormat {
            bold: Some(f.bold),
            italic: Some(f.italic),
            underline: Some(f.underline),
            strike: Some(f.strike),
            highlight: Some(f.highlight.is_some()),
            font: f.font.clone(),
            size: f.size_half_points,
            color: f.color.clone(),
            ..FindFormat::default()
        };
        let here = s.selection().ordered().0;
        let doc = s.doc();
        let paths = bo_model::index::body_paragraphs(doc);
        let style = |id: usize| {
            let p = bo_model::index::para_at(doc, paths.get(id)?)?;
            Some(p.props.style.clone())
        };
        let own = style(here.para);
        let same = |id: usize| style(id) == own;
        let mut out: Vec<Selection> =
            bo_edit::find::find_formatted(s.doc(), "", &bo_edit::FindOptions::default(), &fmt)
                .unwrap_or_default()
                .into_iter()
                .filter(|m| m.start < m.end && same(m.para))
                .map(|m| Selection {
                    anchor: Pos::new(m.para, m.start),
                    focus: Pos::new(m.last_para(), m.end),
                })
                .collect();
        // Typing goes to the stretch the caret is in.
        if let Some(i) = out.iter().position(|r| here >= r.anchor && r.focus >= here) {
            let own = out.remove(i);
            out.push(own);
        }
        out
    }

    fn select_one(&mut self, selection: Selection) {
        if let Some(s) = self.session.as_mut() {
            s.set_selection(selection);
        }
    }

    /// A command on every range, as one undo step.
    fn ranges_edit(
        &mut self,
        cmd: &Command,
        all: &[Selection],
        now: Option<i64>,
    ) -> crate::Result<EditResult> {
        let last = self
            .session
            .as_ref()
            .ok_or(EngineError::NoDocument)?
            .selection();
        let depth = self
            .session
            .as_ref()
            .map_or(0, bo_edit::Session::history_len);
        self.ranges = None;
        let mut dirty = Vec::new();
        let mut error = None;
        let mut clip = None;
        // The ranges after the command; `None`: only a caret is left.
        let mut kept = Some(all.to_vec());
        match cmd {
            Command::Copy => clip = Some(self.ranges_clip(all, now)?),
            Command::Cut | Command::DeleteForward | Command::DeleteWordForward => {
                if matches!(cmd, Command::Cut) {
                    clip = Some(self.ranges_clip(all, now)?);
                }
                for r in all.iter().rev() {
                    self.select_one(*r);
                    let r = self.command_inner(Command::DeleteForward, now)?;
                    dirty.extend(r.dirty);
                    error = error.or(r.error);
                }
                kept = None;
                if let Some(first) = all.first().filter(|_| error.is_none()) {
                    self.select_one(Selection::caret(first.anchor));
                }
            }
            Command::Paste { .. } => {
                let mut end = None;
                for r in all.iter().rev() {
                    self.select_one(*r);
                    let r = self.command_inner(cmd.clone(), now)?;
                    dirty.extend(r.dirty);
                    error = error.or(r.error);
                    // The caret ends behind the last one; earlier ones do not move it
                    // against the end of the text.
                    end = end.or_else(|| Some(self.tail_of(r.selection.focus)));
                }
                kept = None;
                if let Some(end) = end {
                    self.select_one(Selection::caret(self.at_end(end)));
                }
            }
            Command::MoveText { to, copy } => {
                let inside = |r: &Selection| *to >= r.anchor && r.focus >= *to;
                if !all.iter().any(inside) {
                    let clip = self.ranges_clip(all, now)?;
                    let mut target = *to;
                    if !*copy {
                        for r in all.iter().rev() {
                            let rest = self.tail_of(target);
                            self.select_one(*r);
                            dirty.extend(self.command_inner(Command::DeleteForward, now)?.dirty);
                            if r.anchor < target {
                                target = self.at_end(rest);
                            }
                        }
                    }
                    self.select_one(Selection::caret(target));
                    let paste = Command::Paste {
                        internal: Some(clip.internal),
                        html: None,
                        text: None,
                        mode: None,
                    };
                    let r = self.command_inner(paste, now)?;
                    dirty.extend(r.dirty);
                    error = error.or(r.error);
                    self.select_one(Selection {
                        anchor: target,
                        focus: r.selection.focus,
                    });
                    kept = None;
                }
            }
            _ => {
                let on = if matches!(cmd, Command::FormatParagraph { .. }) {
                    by_paragraph(all)
                } else {
                    all.to_vec()
                };
                let mut now_at = all.to_vec();
                (dirty, error) = self.each_range(cmd, &on, &mut now_at, now)?;
                kept = Some(now_at);
            }
        }
        if let Some(s) = self.session.as_mut() {
            s.merge_history_since(depth);
        }
        if let Some(mut ranges) = kept {
            // The last range stays the last one.
            let o = ordered(last);
            let i = all
                .iter()
                .position(|r| o.anchor >= r.anchor && r.focus >= o.focus)
                .unwrap_or(ranges.len() - 1);
            let own = ranges.remove(i);
            self.select_one(own);
            self.keep_ranges(ranges);
        }
        dirty.extend(self.relayout()?);
        dirty.sort_unstable();
        dirty.dedup();
        let r = self.edit_result(dirty, (None, None, clip), error)?;
        Ok(self.with_ranges(r))
    }

    /// A position counted from the end of the text: paragraphs from the last one, bytes from
    /// the end of its paragraph. Changes before it leave it as it is.
    pub(crate) fn tail_of(&self, p: Pos) -> (usize, usize) {
        let n = self
            .session
            .as_ref()
            .map_or(0, bo_edit::Session::paragraph_count);
        (
            n.saturating_sub(p.para),
            self.para_len(p.para).saturating_sub(p.offset),
        )
    }

    pub(crate) fn at_end(&self, (paras, bytes): (usize, usize)) -> Pos {
        let n = self
            .session
            .as_ref()
            .map_or(0, bo_edit::Session::paragraph_count);
        let para = n.saturating_sub(paras);
        Pos::new(para, self.para_len(para).saturating_sub(bytes))
    }

    fn para_len(&self, id: usize) -> usize {
        self.session
            .as_ref()
            .and_then(|s| s.para_text(id))
            .map_or(0, |t| t.len())
    }

    /// Runs a formatting command on each of `on`; `track` are positions that follow a change of
    /// the text's length (change of case). A toggle turns its property on everywhere unless all
    /// have it, as for one selection.
    pub(crate) fn each_range(
        &mut self,
        cmd: &Command,
        on: &[Selection],
        track: &mut [Selection],
        now: Option<i64>,
    ) -> crate::Result<(Vec<usize>, Option<String>)> {
        let flag = |f: &bo_edit::FormatState| match cmd {
            Command::FormatText { format } => match format {
                CharFormat::Bold => Some(f.bold),
                CharFormat::Italic => Some(f.italic),
                CharFormat::Underline => Some(f.underline),
                CharFormat::Strike => Some(f.strike),
                CharFormat::Superscript => Some(f.superscript),
                CharFormat::Subscript => Some(f.subscript),
                _ => None,
            },
            Command::FormatParagraph { format } => match format {
                ParaFormat::Bullets => Some(f.bullets),
                ParaFormat::Numbering => Some(f.numbering),
                _ => None,
            },
            _ => None,
        };
        let states: Vec<Option<bool>> = on
            .iter()
            .map(|r| {
                let s = self.session.as_mut()?;
                s.set_selection(*r);
                flag(&s.format_state())
            })
            .collect();
        let all_on = states.iter().all(|f| *f == Some(true));
        let (mut dirty, mut error) = (Vec::new(), None);
        for (r, state) in on.iter().zip(&states).rev() {
            if !all_on && *state == Some(true) {
                continue;
            }
            // Through the command: a selection of cells or a field is adjusted as always.
            self.command_inner(Command::SetSelection { selection: *r }, now)?;
            let end = r.ordered().1;
            let len = self.para_len(end.para);
            let r = self.command_inner(cmd.clone(), now)?;
            dirty.extend(r.dirty);
            error = error.or(r.error);
            let new = self.para_len(end.para);
            if new != len {
                for p in track
                    .iter_mut()
                    .flat_map(|t| [&mut t.anchor, &mut t.focus])
                    .filter(|p| p.para == end.para && p.offset >= end.offset)
                {
                    p.offset = (p.offset + new).saturating_sub(len);
                }
            }
        }
        Ok((dirty, error))
    }

    /// Clipboard of the ranges: their text one after the other; as plain text one per line.
    fn ranges_clip(&mut self, all: &[Selection], now: Option<i64>) -> crate::Result<ClipOut> {
        let mut blocks: Vec<Block> = Vec::new();
        let mut text = Vec::new();
        for r in all {
            self.command_inner(Command::SetSelection { selection: *r }, now)?;
            let Some(s) = self.session.as_ref() else {
                break;
            };
            let c = s.copy();
            text.push(c.text);
            let mut next = serde_json::from_str::<Vec<Block>>(&c.internal)
                .unwrap_or_default()
                .into_iter();
            // A range that ends inside a paragraph goes on in the next one's first.
            match (blocks.last_mut(), next.next()) {
                (Some(Block::Paragraph(a)), Some(Block::Paragraph(b))) => a.runs.extend(b.runs),
                (_, Some(b)) => blocks.push(b),
                (_, None) => {}
            }
            blocks.extend(next);
        }
        let html = self
            .session
            .as_ref()
            .map(|s| bo_edit::html::to_html(s.doc(), &blocks))
            .unwrap_or_default();
        Ok(ClipOut {
            text: text.join("\n"),
            html,
            internal: serde_json::to_string(&blocks).unwrap_or_default(),
            png: None,
        })
    }
}

#[cfg(test)]
#[path = "ranges_tests.rs"]
mod tests;
