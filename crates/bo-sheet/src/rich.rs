//! Cell text whose parts have fonts of their own (ECMA-376 Part 1, §18.4.4 r, §18.4.7 rPr).
//!
//! Measured black-box in thirteen cells: a line of text is as high as a row of the largest font
//! on it, its line break included, and the font of the cell counts only where its text has it;
//! superscript and subscript have two thirds of the size, half of it above the line and a fifth
//! below it.

use crate::fit::FitFont;
use crate::geometry::row_px;
use bo_model::sheet::{Cell, CellRange, CellValue, Font, TextRun, Worksheet};
use bo_text::FontManager;
use std::ops::Range;

/// Size of superscript and subscript.
const SCRIPT: f64 = 2.0 / 3.0;
/// How far superscript stands above the line, of the full size.
const RAISED: f64 = 0.5;
/// How far subscript stands below it.
const LOWERED: f64 = 0.2;

/// A part of a cell's text in one font.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Bytes of the text.
    pub range: Range<usize>,
    /// Its font, at the size it is drawn.
    pub font: Font,
    /// The size before it was made superscript or subscript.
    pub full: f64,
    /// Points above the line.
    pub rise: f64,
    /// The run has no font of its own.
    pub inherits: bool,
}

/// The runs of `cell` when its text is shown as it is stored and a part has its own font.
#[must_use]
pub fn runs(cell: &Cell, shown: &str, own: &Font) -> Option<Vec<Run>> {
    let CellValue::RichText(parts) = &cell.value else {
        return None;
    };
    if parts.iter().all(|r| r.font.is_none()) {
        return None;
    }
    let mut out = Vec::with_capacity(parts.len());
    let mut at = 0;
    for part in parts {
        let end = at + part.text.len();
        // A number format can add to the text or replace it: one font then.
        if shown.get(at..end) != Some(part.text.as_str()) {
            return None;
        }
        let mut font = part.font.clone().unwrap_or_else(|| own.clone());
        if font.name.is_none() {
            font.name.clone_from(&own.name);
        }
        let full = font.size.or(own.size).unwrap_or(11.0);
        let (k, rise) = match font.vert_align.as_deref() {
            Some("superscript") => (SCRIPT, RAISED * full),
            Some("subscript") => (SCRIPT, -LOWERED * full),
            _ => (1.0, 0.0),
        };
        font.size = Some(full * k);
        out.push(Run {
            range: at..end,
            font,
            full,
            rise,
            inherits: part.font.is_none(),
        });
        at = end;
    }
    (at == shown.len()).then_some(out)
}

/// The runs of a cell whose text was edited to `text` (F2, not typed anew): characters typed
/// between others have the font of the one before them, at the start that of the first
/// (measured black-box). `None`: one font is left, that of the cell.
#[must_use]
pub fn edited(runs: &[TextRun], text: &str) -> Option<Vec<TextRun>> {
    let mut runs = runs.to_vec();
    // An editor gives a line break back without its carriage return.
    if !text.contains('\r') {
        for r in &mut runs {
            r.text.retain(|c| c != '\r');
        }
    }
    let old: String = runs.iter().map(|r| r.text.as_str()).collect();
    let same = |(a, b): &(char, char)| a == b;
    let front: usize = (old.chars().zip(text.chars()))
        .take_while(same)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let back: usize = (old[front..].chars().rev())
        .zip(text[front..].chars().rev())
        .take_while(same)
        .map(|(c, _)| c.len_utf8())
        .sum();
    if front + back == 0 {
        return None;
    }
    let (gone, new) = (front..old.len() - back, &text[front..text.len() - back]);
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len());
    let mut at = 0;
    let mut open = !new.is_empty();
    for run in runs {
        let range = at..at + run.text.len();
        at = range.end;
        let keep = |part: Range<usize>| {
            within(&range, &part).map_or("", |r| {
                &run.text[r.start - range.start..r.end - range.start]
            })
        };
        let mut kept = keep(0..gone.start).to_owned();
        if open && range.end >= front && !range.is_empty() {
            kept.push_str(new);
            open = false;
        }
        kept.push_str(keep(gone.end..old.len()));
        if kept.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.font == run.font => last.text.push_str(&kept),
            _ => out.push(TextRun {
                text: kept,
                font: run.font,
            }),
        }
    }
    out.iter().any(|r| r.font.is_some()).then_some(out)
}

/// Changes the fonts the parts of texts in `range` have of their own.
pub(crate) fn restyle(ws: &mut Worksheet, range: CellRange, change: &dyn Fn(&Font) -> Font) {
    let rows = (range.first.row, 0)..=(range.last.row, u32::MAX);
    for (_, cell) in (ws.cells.range_mut(rows))
        .filter(|((_, c), _)| (range.first.col..=range.last.col).contains(c))
    {
        if let CellValue::RichText(runs) = &mut cell.value {
            for font in runs.iter_mut().filter_map(|r| r.font.as_mut()) {
                *font = change(font);
            }
        }
    }
}

/// Texts in `range` lose the fonts of their parts.
pub(crate) fn flatten(ws: &mut Worksheet, range: CellRange) {
    let rows = (range.first.row, 0)..=(range.last.row, u32::MAX);
    for (_, cell) in (ws.cells.range_mut(rows))
        .filter(|((_, c), _)| (range.first.col..=range.last.col).contains(c))
    {
        if matches!(cell.value, CellValue::RichText(_)) {
            cell.value = CellValue::Text(cell.value.as_text().unwrap_or_default());
        }
    }
}

/// The part of `range` in `run`.
#[must_use]
pub fn within(run: &Range<usize>, range: &Range<usize>) -> Option<Range<usize>> {
    let (a, b) = (run.start.max(range.start), run.end.min(range.end));
    (a < b).then_some(a..b)
}

/// Height in pixels of the line `range` of `text`, at `ppp` device pixels a point.
pub fn line_px(
    runs: &[Run],
    text: &str,
    range: &Range<usize>,
    fonts: &mut FontManager,
    ppp: f64,
) -> f64 {
    // The space or line break it ends with belongs to it.
    let more = usize::from(text[range.end..].starts_with(['\n', ' ']));
    let line = range.start..range.end + more;
    let (mut px, mut above, mut below) = (0.0_f64, 0.0_f64, 0.0_f64);
    for run in runs.iter().filter(|r| within(&r.range, &line).is_some()) {
        let name = run.font.name.as_deref().unwrap_or("Calibri");
        px = px.max(row_px(name, run.full, fonts, ppp));
        // What a small character leaves the line by (measured at 11 and at 20 points).
        if run.rise > 0.0 {
            above = above.max((0.18 * run.full * ppp).floor());
        } else if run.rise < 0.0 {
            below = below.max((0.1 * run.full * ppp).floor());
        }
    }
    px + above + below
}

/// Runs measured in the whole pixels of a screen.
#[derive(Debug, Clone)]
pub struct RichFit(Vec<(Range<usize>, FitFont)>);

impl RichFit {
    /// `None` when a font is missing.
    pub fn new(runs: &[Run], fonts: &mut FontManager, ppp: f64) -> Option<RichFit> {
        runs.iter()
            .map(|r| Some((r.range.clone(), FitFont::new(&r.font, fonts, ppp)?)))
            .collect::<Option<Vec<_>>>()
            .map(RichFit)
    }

    /// The font of the first run.
    pub(crate) fn first(&self) -> Option<&FitFont> {
        self.0.first().map(|(_, f)| f)
    }

    /// Whether all widths are those of the fonts asked for, to the pixel.
    #[must_use]
    pub fn exact(&self) -> bool {
        self.0.iter().all(|(_, f)| f.exact())
    }

    /// Width in pixels of the part `range` of `text`.
    pub fn extent(&self, fonts: &mut FontManager, text: &str, range: &Range<usize>) -> f64 {
        self.0
            .iter()
            .filter_map(|(r, f)| Some((within(r, range)?, f)))
            .map(|(r, f)| f.extent(fonts, &text[r]))
            .sum()
    }

    /// Width of the part as it is drawn, points.
    pub(crate) fn drawn(&self, fonts: &mut FontManager, text: &str, range: &Range<usize>) -> f64 {
        self.0
            .iter()
            .filter_map(|(r, f)| Some((within(r, range)?, f)))
            .map(|(r, f)| f.drawn(fonts, &text[r]))
            .sum()
    }
}
