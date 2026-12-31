//! Round 40: what a paragraph keeps while it is edited: lines that were ended on purpose, rules
//! drawn under its words, the width of the column it stands in.
use super::{Align, BlockEdit, RunStyle, VLine};
use crate::objects::{ObjectKind, PageObject};
use crate::paragraph::TextBlock;
use crate::PdfDocument;

/// The usual space between the words of a line, in points.
fn word_gap(l: &VLine) -> Option<f32> {
    let chars: Vec<char> = l.text.trim_end().chars().collect();
    let mut gaps: Vec<f32> = (1..chars.len().saturating_sub(1))
        .filter(|&i| chars[i] == ' ' && chars[i - 1] != ' ' && chars[i + 1] != ' ')
        .filter_map(|i| Some(l.boxes.get(i + 1)?[0] - l.boxes.get(i - 1)?[2]))
        .collect();
    gaps.sort_by(f32::total_cmp);
    gaps.get(gaps.len() / 2).copied()
}

/// Whether two lines are a justified paragraph: the words of the first are further apart than
/// those of the last.
pub(super) fn stretched(first: &VLine, last: &VLine) -> bool {
    let em = first.size.max(1.0);
    match (word_gap(first), word_gap(last)) {
        (Some(a), Some(b)) => a > b + 0.03 * em && first.bbox[2] >= last.bbox[2] - 0.3 * em,
        _ => false,
    }
}

impl BlockEdit {
    /// Lines ended on purpose (each line of a centred heading, short lines of an address) stay
    /// lines: their ends become line breaks, a word more in one does not run into the next.
    pub(super) fn keep_lines(&mut self) {
        let n = self.text.len().min(self.line_of.len());
        if self.lines < 2 || self.align == Align::Justify || self.indent > 0.5 {
            return;
        }
        let along = |b: &[f32; 4], k: usize| b[k] * self.u.0 + b[1] * self.u.1;
        let em = self.styles.first().map_or(10.0, |s| s.size);
        let start = self.origin.0 * self.u.0 + self.origin.1 * self.u.1;
        for i in 1..n {
            if self.line_of[i] == self.line_of[i - 1] {
                continue;
            }
            // The space that joins the two lines.
            let at = if self.text[i - 1] == ' ' {
                i - 1
            } else if self.text[i] == ' ' {
                i
            } else {
                continue;
            };
            let ended = self.align != Align::Left || {
                let next = at + 1;
                let end = (next..n).find(|&j| self.text[j] == ' ').unwrap_or(n);
                let word = along(&self.char_boxes[end - 1], 2)
                    - along(&self.char_boxes[next.min(end - 1)], 0);
                let last = at.saturating_sub(1);
                along(&self.char_boxes[last], 2) - start + 0.3 * em + word < self.width - 0.7 * em
            };
            if ended {
                self.text[at] = '\n';
            }
        }
    }

    /// Rules drawn under (or through) words of the paragraph become the style of these words,
    /// so they go where the words go. Returns their places in the page content.
    pub(super) fn take_rules(
        &mut self,
        objs: &[PageObject],
        content: &[u8],
    ) -> Vec<(usize, usize)> {
        if self.u.0 < 0.999 {
            return Vec::new();
        }
        let n = self.text.len().min(self.char_boxes.len());
        let mut out = Vec::new();
        for o in objs {
            let r = o.bbox;
            let near = r[0] >= self.bbox[0] - 1.5
                && r[2] <= self.bbox[2] + 1.5
                && r[1] >= self.bbox[1]
                && r[3] <= self.bbox[3] + 3.0;
            if o.kind != ObjectKind::Path || !near || r[3] - r[1] > 1.6 || r[2] - r[0] < 3.0 {
                continue;
            }
            // A path that clips what follows has to stay.
            let clips = content.get(o.rec.span.0..o.rec.span.1).is_none_or(|b| {
                b.split(u8::is_ascii_whitespace)
                    .any(|t| t == b"W" || t == b"W*")
            });
            if clips {
                continue;
            }
            let y = f32::midpoint(r[1], r[3]);
            for line in 0..self.lines {
                let on: Vec<usize> = (0..n)
                    .filter(|&i| self.line_of.get(i) == Some(&line) && self.text[i] != '\n')
                    .filter(|&i| {
                        let b = self.char_boxes[i];
                        let c = f32::midpoint(b[0], b[2]);
                        c > r[0] && c < r[2]
                    })
                    .collect();
                let (Some(&a), Some(&z)) = (on.first(), on.last()) else {
                    continue;
                };
                let size = self.styles[self.style_of[a]].size;
                let base = self.origin.1 + line as f32 * self.pitch;
                let ends = (self.char_boxes[a][0] - r[0]).abs() < 0.2 * size
                    && (self.char_boxes[z][2] - r[2]).abs() < 0.35 * size;
                let under = y > base && y < base + 0.3 * size;
                let through = y < base - 0.15 * size && y > base - 0.45 * size;
                if !ends || !(under || through) {
                    continue;
                }
                for i in on {
                    let mut new = self.styles[self.style_of[i]].clone();
                    if under {
                        new.underline = true;
                    } else {
                        new.strike = true;
                    }
                    let k = self.styles.iter().position(|s| *s == new);
                    self.style_of[i] = k.unwrap_or_else(|| {
                        self.styles.push(new);
                        self.styles.len() - 1
                    });
                }
                out.push(o.rec.span);
                break;
            }
        }
        out
    }

    /// Give a heading or a single line the width of the column it stands in: `column` are the
    /// paragraphs right before and after it, `objs` what else is on the page.
    pub(crate) fn fit_column(&mut self, column: &[TextBlock], objs: &[PageObject], page: f32) {
        let upright = self.u.0 > 0.999 && self.width.is_finite();
        if !upright || self.align == Align::Justify || (self.lines > 1 && self.align == Align::Left)
        {
            return;
        }
        let em = self.styles.first().map_or(10.0, |s| s.size).max(1.0);
        let [x0, y0, x1, y1] = self.bbox;
        let wide = column.iter().filter(|b| b.lines > 1);
        let (l, r) = wide.fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), b| {
            (l.min(b.bbox[0]), r.max(b.bbox[2]))
        });
        let found = l <= x0 + 1.0 && r >= x1 - 1.0;
        let centre = f32::midpoint(x0, x1);
        if self.lines == 1
            && found
            && x0 - l > 1.5 * em
            && r - x1 > 1.5 * em
            && (centre - f32::midpoint(l, r)).abs() < 0.4 * em
        {
            self.align = Align::Center;
        }
        let (mut l, mut r) = if found {
            (l, r)
        } else {
            let margin = x0.clamp(0.0, 36.0);
            (margin, (page - margin).max(x1))
        };
        // Not over the sides of a table cell.
        let (left, right) = crate::rules41::RuledLines::of(objs).beside(self.bbox);
        if let Some(x) = left {
            l = l.max((x + 0.3 * em).min(x0));
        }
        if let Some(x) = right {
            r = r.min((x - 0.3 * em).max(x1));
        }
        // Not into the text beside it.
        for o in objs {
            let b = o.bbox;
            if o.kind == ObjectKind::Text
                && !o.text.trim().is_empty()
                && b[1] < y1 - 0.2 * em
                && b[3] > y0 + 0.2 * em
            {
                if b[0] >= x1 {
                    r = r.min((b[0] - 0.4 * em).max(x1));
                } else if b[2] <= x0 {
                    l = l.max((b[2] + 0.4 * em).min(x0));
                }
            }
        }
        match self.align {
            Align::Center => {
                let half = (centre - l).min(r - centre).max((x1 - x0) / 2.0);
                self.origin.0 = centre - half;
                self.width = 2.0 * half + 0.5;
            }
            Align::Right => {
                self.origin.0 = l;
                self.width = x1 - l + 0.5;
            }
            _ => self.width = r - self.origin.0 + 0.5,
        }
    }
}

/// Text taken out of a paragraph with the look of each character, for another one.
#[derive(Debug, Clone, Default)]
pub struct StyledText {
    text: Vec<char>,
    style_of: Vec<usize>,
    styles: Vec<RunStyle>,
}

impl BlockEdit {
    /// Insert `t` at `at` as it looked; returns the place after it.
    pub fn insert_styled(&mut self, at: usize, t: &StyledText) -> usize {
        let at = at.min(self.text.len()).min(self.style_of.len());
        let to: Vec<usize> = t
            .styles
            .iter()
            .map(|s| {
                let k = self.styles.iter().position(|own| own == s);
                k.unwrap_or_else(|| {
                    self.styles.push(s.clone());
                    self.styles.len() - 1
                })
            })
            .collect();
        let styles = t.style_of.iter().map(|k| to.get(*k).copied().unwrap_or(0));
        self.style_of.splice(at..at, styles);
        self.text.splice(at..at, t.text.iter().copied());
        at + t.text.len()
    }
}

impl PdfDocument {
    /// Take the paragraph `block` off page `index`, its underlines too; what it said and how
    /// it looked comes back (a join puts it into another paragraph).
    pub fn take_text(&mut self, index: usize, block: &TextBlock) -> Result<StyledText, String> {
        let mut e = self.begin_block_edit(index, block)?;
        let n = e.text.len();
        let mut taken = StyledText {
            text: e.text.clone(),
            style_of: e.style_of.clone(),
            styles: e.styles.clone(),
        };
        taken.style_of.resize(n, 0);
        e.remove(0, n);
        let r = self.block_edit_update(&mut e);
        self.end_block_edit(&e);
        r.map(|()| taken)
    }
}

#[cfg(test)]
#[path = "paragraph40_tests.rs"]
mod tests;
