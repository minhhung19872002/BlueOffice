//! What moves when a paragraph being edited grows or shrinks by whole lines.
//!
//! Observed in the reference editor (black-box, `docs/ui/REPORT-editor.md` round 7): Edit Text
//! groups paragraphs that follow each other closely in one column into one box; when the
//! paragraph being typed in gets more lines, the paragraphs after it in that box move down with
//! it while typing (and up again when it loses lines). Everything else — rules, images, a
//! paragraph further down after a larger gap — stays where it is and is overlapped. With
//! Reflow Editing on, everything below the paragraph moves instead.
//!
//! The followers are written like a move of page objects (`transform_objects`): text runs are
//! neutralised where they were and written again at the end of the prefix, other objects are
//! wrapped in `q … cm … Q` in place. The prefix still leaves the graphics state as it found it
//! (the typing fast path relies on that).
use crate::interp::{invert, mul, TextState, M};
use crate::objects::{deleted_run, matrix, show_operator, text_object, ObjectKind, PageObject};
use crate::paragraph::{text_blocks, BlockEdit, TextBlock};
use crate::rules41::RuledLines;
use crate::PdfDocument;

/// What follows a paragraph being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushMode {
    /// The paragraphs after it in its box (the reference editor's default).
    Box,
    /// Everything below it on the page (Reflow Editing on).
    Below,
}

/// One object that moves with the paragraph.
#[derive(Debug, Clone)]
pub(crate) struct Follower {
    span: (usize, usize),
    /// Its CTM relative to default user space and the inverse.
    ctm_u: M,
    inv_ctm: M,
    /// A text run: its state, the operators that neutralise it and its showing operator.
    text: Option<(TextState, Vec<u8>, Vec<u8>)>,
}

/// The two runs are shown alike: only their places differ.
fn alike(a: &TextState, b: &TextState) -> bool {
    a.font == b.font
        && a.size == b.size
        && a.tc == b.tc
        && a.tw == b.tw
        && a.th == b.th
        && a.tl == b.tl
        && a.rise == b.rise
        && a.mode == b.mode
        && a.fill == b.fill
        && a.stroke == b.stroke
}

/// The followers of a block edit and the prefix they were found in.
#[derive(Debug, Clone)]
pub(crate) struct Push {
    original: Vec<u8>,
    pub(crate) followers: Vec<Follower>,
    base: M,
    inv_base: M,
    /// Lines of the paragraph when the edit began.
    lines0: usize,
    /// Shift now applied to the followers (page points, along the block's line direction).
    applied: f32,
    /// Box of the paragraphs after it in its box where they were (Box mode, page points).
    group: Option<[f32; 4]>,
    /// Box of the paragraphs before it in its box (Box mode; they stay where they are). The
    /// reference editor's frame starts at the box's first paragraph (BlueEditor round 10).
    lead: Option<[f32; 4]>,
}

impl Push {
    /// The prefix with the followers moved by `d` page points.
    fn content(&self, d: (f32, f32)) -> Vec<u8> {
        if self.followers.is_empty() || (d.0.abs() < 1e-4 && d.1.abs() < 1e-4) {
            return self.original.clone();
        }
        let m_user = mul(
            mul(self.base, [1.0, 0.0, 0.0, 1.0, d.0, d.1]),
            self.inv_base,
        );
        let mut edits: Vec<((usize, usize), Vec<u8>)> = Vec::new();
        let mut tail = Vec::new();
        // Runs that look alike share a text object (browsers place each letter on its own).
        let mut open: Option<(&TextState, M)> = None;
        for f in &self.followers {
            if let Some((ts, gone, show)) = &f.text {
                edits.push((f.span, gone.clone()));
                let tm = mul(mul(mul(ts.tm, f.ctm_u), m_user), f.inv_ctm);
                if open.is_some_and(|(o, m)| m == f.ctm_u && alike(o, ts)) {
                    tail.truncate(tail.len() - b" ET Q\n".len());
                    tail.extend_from_slice(format!(" {} Tm ", matrix(tm)).as_bytes());
                    tail.extend_from_slice(show);
                    tail.extend_from_slice(b" ET Q\n");
                } else {
                    tail.extend(text_object(ts, &ts.font, f.ctm_u, tm, show));
                }
                open = Some((ts, f.ctm_u));
            } else {
                let x = mul(mul(f.ctm_u, m_user), f.inv_ctm);
                let mut with = format!("q {} cm\n", matrix(x)).into_bytes();
                with.extend_from_slice(self.original.get(f.span.0..f.span.1).unwrap_or(&[]));
                with.extend_from_slice(b"\nQ");
                edits.push((f.span, with));
            }
        }
        let mut out = self.original.clone();
        edits.sort_by_key(|e| std::cmp::Reverse(e.0 .0));
        for ((a, b), with) in edits {
            if a <= b && b <= out.len() {
                out.splice(a..b, with);
            }
        }
        out.extend(tail);
        out
    }
}

/// Indices of the objects of `objs` that follow a paragraph with box `bbox` and font size
/// `size` in `mode`; with `cells` only those up to the next ruled line.
fn followers_of(
    objs: &[PageObject],
    bbox: [f32; 4],
    size: f32,
    mode: PushMode,
    cells: bool,
) -> Vec<usize> {
    let shown = |o: &PageObject| o.kind != ObjectKind::Text || !o.text.trim().is_empty();
    match mode {
        PushMode::Below => objs
            .iter()
            .enumerate()
            .filter(|(_, o)| shown(o) && o.bbox[1] >= bbox[3] - 1.0)
            .map(|(i, _)| i)
            .collect(),
        PushMode::Box => {
            // Paragraphs below in the same column, each starting within two lines of the
            // one before (the reference editor's box); the first larger gap ends the box.
            let mut below: Vec<_> = text_blocks(objs)
                .into_iter()
                .filter(|b| b.bbox[1] >= bbox[3] - 0.25 * size)
                .filter(|b| b.bbox[0] < bbox[2] && b.bbox[2] > bbox[0])
                .collect();
            below.sort_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1]));
            let mut bottom = bbox[3];
            let rules = RuledLines::of(objs);
            let mut out = Vec::new();
            for b in below {
                if b.bbox[1] - bottom > 2.0 * size.max(b.font_size) {
                    break;
                }
                let above = [bbox[0], bbox[1], bbox[2], bottom];
                if cells && rules.between_texts(above, b.bbox, b.font_size.max(1.0)) {
                    break;
                }
                bottom = bottom.max(b.bbox[3]);
                out.extend(b.ids.iter().copied().filter(|&i| shown(&objs[i])));
                out.extend(marks_of(objs, b.bbox, b.font_size.max(1.0)));
            }
            out
        }
    }
}

/// What is drawn for a paragraph and has to stay with it (round 40; the reference editor leaves
/// these behind): the bullet before it, rules under its words, a colour behind them.
fn marks_of(objs: &[PageObject], b: [f32; 4], size: f32) -> impl Iterator<Item = usize> + '_ {
    let lines = b[3] - b[1];
    objs.iter()
        .enumerate()
        .filter(move |(_, o)| {
            let r = o.bbox;
            let mid = f32::midpoint(r[1], r[3]);
            !matches!(o.kind, ObjectKind::Text | ObjectKind::Shading)
                && r[0] >= b[0] - 3.0 * size
                && r[2] <= b[2] + 0.5 * size
                && mid > b[1]
                && mid < b[3] + 0.15 * size
                && r[3] - r[1] <= lines + 0.6 * size
        })
        .map(|(i, _)| i)
}

/// Box of the paragraphs above a paragraph with box `bbox` in the same column, each ending
/// within two lines of the one below it (the start of the reference editor's box).
fn leaders_box(objs: &[PageObject], bbox: [f32; 4], size: f32) -> Option<[f32; 4]> {
    leaders(objs, bbox, size, true)
        .iter()
        .map(|b| b.bbox)
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

/// The paragraphs around one with box `bbox`: those of its box before it and right after it.
fn column_of(objs: &[PageObject], bbox: [f32; 4], size: f32) -> Vec<TextBlock> {
    let mut out = leaders(objs, bbox, size, false);
    let ids = followers_of(objs, bbox, size, PushMode::Box, false);
    out.extend(
        text_blocks(objs)
            .into_iter()
            .filter(|b| b.ids.iter().any(|i| ids.contains(i))),
    );
    out
}

fn leaders(objs: &[PageObject], bbox: [f32; 4], size: f32, cells: bool) -> Vec<TextBlock> {
    let rules = RuledLines::of(objs);
    let mut above: Vec<_> = text_blocks(objs)
        .into_iter()
        .filter(|b| b.bbox[3] <= bbox[1] + 0.25 * size)
        .filter(|b| b.bbox[0] < bbox[2] && b.bbox[2] > bbox[0])
        .collect();
    above.sort_by(|a, b| b.bbox[3].total_cmp(&a.bbox[3]));
    let mut top = bbox[1];
    let mut out = Vec::new();
    for b in above {
        if top - b.bbox[3] > 2.0 * size.max(b.font_size) {
            break;
        }
        let below = [bbox[0], top, bbox[2], bbox[3]];
        if cells && rules.between_texts(b.bbox, below, b.font_size.max(1.0)) {
            break;
        }
        top = top.min(b.bbox[1]);
        out.push(b);
    }
    out
}

impl BlockEdit {
    /// Take the space between paragraphs from the next one of the box, else the one before: a
    /// paragraph end typed here gets the same. Lines that were ended on purpose have none.
    fn space_like(&mut self, objs: &[PageObject], size: f32) {
        if self.across().1 < 0.999 || self.text.contains(&'\n') {
            return;
        }
        let gap = self.line_gap();
        let alike = |b: &&TextBlock| (b.font_size - size).abs() < 0.15 * size;
        let below = followers_of(objs, self.bbox, size, PushMode::Box, true);
        let blocks = text_blocks(objs);
        let next = blocks
            .iter()
            .filter(|b| b.ids.first().is_some_and(|i| below.contains(i)))
            .min_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1]))
            .filter(alike)
            .map(|b| b.bbox[1] - self.bbox[3]);
        let above = leaders(objs, self.bbox, size, true);
        let space = next.or_else(|| {
            let b = above.first().filter(alike)?;
            Some(self.bbox[1] - b.bbox[3])
        });
        // Less is how the lines happen to stand.
        self.after = space.map_or(0.0, |s| s - gap).max(0.0);
        if self.after < 0.05 * size {
            self.after = 0.0;
        }
    }

    /// Shift now applied to what follows the paragraph (page points; 0 without followers).
    #[must_use]
    pub fn follower_shift(&self) -> f32 {
        self.push.as_ref().map_or(0.0, |p| p.applied)
    }

    /// The editing frame (page points): the paragraph and the paragraphs after it in its box
    /// where they are now — the reference editor frames the whole box.
    #[must_use]
    pub fn frame(&self) -> [f32; 4] {
        let mut b = self.bbox;
        if let Some(l) = self.push.as_ref().and_then(|p| p.lead) {
            b = [
                b[0].min(l[0]),
                b[1].min(l[1]),
                b[2].max(l[2]),
                b[3].max(l[3]),
            ];
        }
        let Some((g, d)) = self.push.as_ref().and_then(|p| Some((p.group?, p.applied))) else {
            return b;
        };
        let (vx, vy) = self.across();
        let g = [g[0] + vx * d, g[1] + vy * d, g[2] + vx * d, g[3] + vy * d];
        [
            b[0].min(g[0]),
            b[1].min(g[1]),
            b[2].max(g[2]),
            b[3].max(g[3]),
        ]
    }

    /// Width the paragraph's lines wrap at (points).
    #[must_use]
    pub fn wrap_width(&self) -> f32 {
        self.width
    }

    /// Wrap the lines at `w` points (dragging the frame's side; at least 12 points). Lay out
    /// again with [`PdfDocument::block_edit_update`].
    pub fn set_wrap_width(&mut self, w: f32) {
        if w.is_finite() {
            self.width = w.max(12.0);
        }
    }
}

impl PdfDocument {
    /// Make the paragraphs after the one `e` edits (or everything below it) move with it when
    /// it gains or loses lines; takes effect from the next [`PdfDocument::block_edit_update`].
    pub fn block_edit_push(&mut self, e: &mut BlockEdit, mode: PushMode) -> Result<(), String> {
        let (base, inv_base) = self.bases(e.page)?;
        let objs = self.objects_in(e.page, Some(&e.prefix))?;
        let size = e.styles.first().map_or(10.0, |s| s.size).max(1.0);
        let mut ids = followers_of(&objs, e.bbox, size, mode, true);
        ids.sort_unstable();
        ids.dedup();
        let column = column_of(&objs, e.bbox, size);
        let page = self.pages.get(e.page).map_or(0.0, |p| p.width);
        e.fit_column(&column, &objs, page);
        e.space_like(&objs, size);
        let group = (mode == PushMode::Box)
            .then(|| {
                ids.iter().map(|&i| objs[i].bbox).reduce(|a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                })
            })
            .flatten();
        let lead = if mode == PushMode::Box {
            leaders_box(&objs, e.bbox, size)
        } else {
            None
        };
        let followers = ids
            .into_iter()
            .filter_map(|i| {
                let rec = &objs[i].rec;
                let ctm_u = mul(rec.ctm, inv_base);
                let inv_ctm = invert(ctm_u)?;
                let text = rec.text.as_ref().map(|ts| {
                    (
                        ts.clone(),
                        deleted_run(rec).into_bytes(),
                        show_operator(rec),
                    )
                });
                Some(Follower {
                    span: rec.span,
                    ctm_u,
                    inv_ctm,
                    text,
                })
            })
            .collect();
        e.push = Some(Push {
            original: e.prefix.clone(),
            followers,
            base,
            inv_base,
            lines0: e.lines,
            applied: 0.0,
            group,
            lead,
        });
        Ok(())
    }
}

/// Move the followers of `e` by the lines it gained or lost since the edit began (rewrites
/// its prefix when that changed).
pub(crate) fn update(e: &mut BlockEdit) {
    let (vx, vy) = e.across();
    let Some(p) = e.push.as_mut() else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let shift = {
        let ends = e.text.iter().filter(|c| **c == '\n').count();
        (e.lines as f32 - p.lines0 as f32) * e.pitch + ends as f32 * e.after
    };
    if (shift - p.applied).abs() < 1e-3 {
        return;
    }
    p.applied = shift;
    e.prefix = p.content((vx * shift, vy * shift));
}
