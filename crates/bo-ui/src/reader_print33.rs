//! Print dialog, round 33, measured on both reference apps with a printer that prints on two
//! sides and collates and with one that does neither: what the printer cannot do is grey, only
//! Scale offers "Auto portrait/landscape", and the reader's Booklet prints on both sides and gives
//! the earlier choice back when it is left.
use super::{
    circle, Field, Handling, Orientation, Part, PrintDialog, PrintLayout, PrintScaling, Range,
    Shown, FOCUS, GROUP, TEXT, WHITE,
};
use crate::{Painter, PathSeg, Rgba, Strings, TextStyle};

/// Dot of a chosen option that cannot be changed.
const GREY_DOT: Rgba = Rgba(195, 195, 195, 255);
/// Lines of the hint about page ranges.
const HINTS: [&str; 3] = [
    "pdfRound33.rangeList",
    "pdfRound33.rangeOpen",
    "pdfRound33.rangeLabels",
];

/// A control for assistive technology.
pub(crate) struct Spot33 {
    pub rect: [f32; 4],
    pub id: String,
    /// Chosen or ticked.
    pub on: bool,
    pub off: bool,
    pub check: bool,
    pub value: bool,
    /// Keys of its name when it is not written on it or at its left.
    pub name: Vec<&'static str>,
}

/// The name of control `p` where the dialog writes none.
fn unwritten(p: Part) -> Vec<&'static str> {
    const UP: &str = "pdfEditor31.a11yUp";
    const DOWN: &str = "pdfEditor31.a11yDown";
    match p {
        Part::Info => vec![HINTS[0], HINTS[1]],
        Part::PagesText => vec!["pdfPrint.pages"],
        Part::ScaleText => vec!["pdfPrint.custom"],
        Part::MarginText => vec!["pdfPrint14.margins"],
        Part::Orientation => vec!["pdfPrint.orientation"],
        Part::What => vec!["pdfPrint.what"],
        Part::Cols => vec!["pdfRound33.columns"],
        Part::Rows => vec!["pdfRound33.rows"],
        Part::ColsUp => vec!["pdfRound33.columns", UP],
        Part::ColsDown => vec!["pdfRound33.columns", DOWN],
        Part::RowsUp => vec!["pdfRound33.rows", UP],
        Part::RowsDown => vec!["pdfRound33.rows", DOWN],
        Part::CopiesUp => vec!["pdfPrint.copies", UP],
        Part::CopiesDown => vec!["pdfPrint.copies", DOWN],
        Part::TileZoomUp => vec!["pdfPrint.tileZoom", UP],
        Part::TileZoomDown => vec!["pdfPrint.tileZoom", DOWN],
        Part::OverlapUp => vec!["pdfPrint.overlap", UP],
        Part::OverlapDown => vec!["pdfPrint.overlap", DOWN],
        Part::PrevPage => vec!["pdfTip.page.prev"],
        Part::NextPage => vec!["pdfTip.page.next"],
        Part::Close => vec!["pdfReader.close"],
        _ => Vec::new(),
    }
}

impl PrintDialog {
    /// The dialog's box and its controls; only those of what lies on top (an open list, the
    /// Advanced or Page Setting panel).
    pub(crate) fn spots33(&self) -> ([f32; 4], Vec<Spot33>) {
        let sub = |(rect, id, on): ([f32; 4], String, bool)| Spot33 {
            check: id == "image",
            value: id.starts_with("margin."),
            rect,
            id,
            on,
            off: false,
            name: Vec::new(),
        };
        if self.sub.open.is_some() {
            let places = self.sub.places33(self.as_image);
            return (self.frame, places.into_iter().map(sub).collect());
        }
        let list = self.parts.iter().filter(|(p, _)| match p {
            // The slider follows the page buttons.
            Part::Slider => false,
            Part::Item(_) => true,
            _ => self.drop.is_none(),
        });
        let spots = list.map(|&(p, rect)| Spot33 {
            rect,
            id: format!("{p:?}"),
            on: self.on33(p),
            off: !matches!(p, Part::Info) && !self.tab_stop(p),
            check: matches!(
                p,
                Part::AsImage
                    | Part::Bleed
                    | Part::Overprint
                    | Part::CutMarks
                    | Part::Labels
                    | Part::PaperByPage
                    | Part::Collate
                    | Part::Gray
                    | Part::Reverse
                    | Part::Duplex
                    | Part::Border
                    | Part::MarginCheck
                    | Part::Rotate
                    | Part::Center
            ),
            value: matches!(
                p,
                Part::Printer
                    | Part::Copies
                    | Part::PagesText
                    | Part::ScaleText
                    | Part::MarginText
                    | Part::TileZoom
                    | Part::Overlap
                    | Part::Cols
                    | Part::Rows
                    | Part::Subset
                    | Part::PerSheet
                    | Part::Order
                    | Part::BookletSubset
                    | Part::Binding
                    | Part::Orientation
                    | Part::What
            ),
            name: unwritten(p),
        });
        (self.frame, spots.collect())
    }

    /// Whether control `p` is ticked or chosen.
    fn on33(&self, p: Part) -> bool {
        match p {
            Part::AsImage => self.as_image,
            Part::Bleed => self.bleed && self.handling == Handling::Scale,
            Part::Overprint => self.overprint,
            Part::CutMarks => self.cut_marks,
            Part::Labels => self.labels,
            Part::PaperByPage => self.paper_by_page,
            Part::Collate => self.collate,
            Part::Gray => self.gray,
            Part::Reverse => self.reverse,
            Part::Duplex => self.duplex,
            Part::Border => self.border,
            Part::MarginCheck => self.margin_on,
            Part::Rotate => self.rotate,
            Part::Center => self.center,
            Part::Range(r) => self.range == r,
            Part::Handling(h) => self.handling == h,
            Part::Flip(long) => self.flip_long == long,
            Part::Scaling(PrintScaling::Custom(_)) => {
                matches!(self.scaling, PrintScaling::Custom(_))
            }
            Part::Scaling(s) => self.scaling == s,
            Part::Item(i) => self.drop.is_some_and(|d| self.item_now(d) == i),
            _ => false,
        }
    }

    /// Id of the control that has the keys.
    pub(crate) fn focus33(&self) -> String {
        if self.sub.open.is_some() {
            return format!("margin.{}", self.sub.typed33());
        }
        let typed = match self.focus {
            Field::Copies => Part::Copies,
            Field::Pages => Part::PagesText,
            Field::Scale => Part::ScaleText,
            Field::TileZoom => Part::TileZoom,
            Field::Overlap => Part::Overlap,
            Field::Cols => Part::Cols,
            Field::Rows => Part::Rows,
            Field::Margin => Part::MarginText,
        };
        format!("{:?}", self.kbd.unwrap_or(typed))
    }

    /// Tile Large Pages: the page previewed and the columns and rows of its sheets.
    pub(super) fn tiles33(&self) -> Option<(usize, (usize, usize))> {
        let PrintLayout::Tile { zoom, overlap, .. } = self.print_layout() else {
            return None;
        };
        let pages = self.pages();
        let at = self.preview_at.min(pages.len().checked_sub(1)?);
        let page = pages[at];
        let area = Self::inner(&self.paper(), self.sub.margins_pt());
        let [.., w, h] = self.part33(page);
        let sheets = crate::reader_impose::tile_grid((w, h), (area[2], area[3]), zoom, overlap);
        Some((page, sheets))
    }

    /// The part of `page` printed (points).
    fn part33(&self, page: usize) -> [f32; 4] {
        let (w, h) = self.size_of(page);
        let view = self.view.filter(|_| self.range == Range::View);
        view.map_or([0.0, 0.0, w, h], |v| v.1)
    }

    /// Steps of the preview: sheets, or pages when each is shown with all its sheets.
    pub(super) fn preview_count33(&self) -> usize {
        if self.handling == Handling::Tile {
            self.pages().len().max(1)
        } else {
            self.sheet_count()
        }
    }

    /// The page on its sheets laid together (measured: in their middle with Auto-Center).
    pub(super) fn tiled33(&self) -> Option<Shown> {
        let PrintLayout::Tile { zoom, .. } = self.print_layout() else {
            return None;
        };
        let (page, _) = self.tiles33()?;
        let src = self.part33(page);
        let zoom = f32::from(zoom) / 100.0;
        let (r, k) = self.paper_rect();
        let (w, h) = (src[2] * zoom * k, src[3] * zoom * k);
        let (x, y) = if self.center {
            (r[0] + (r[2] - w) / 2.0, r[1] + (r[3] - h) / 2.0)
        } else {
            (r[0], r[1])
        };
        Some(Shown {
            page,
            src,
            dest: [x, y, w, h],
            zoom,
            turn: false,
            border: false,
            cut_marks: false,
            tile: None,
        })
    }

    /// The dotted edges of the sheets laid together on `r`, their labels and cut marks.
    pub(super) fn paint_tiles33(&self, p: &mut dyn Painter, s: &Strings, r: [f32; 4]) {
        let Some((page, (cols, rows))) = self.tiles33() else {
            return;
        };
        let (w, h) = (r[2] / cols as f32, r[3] / rows as f32);
        let dots = |p: &mut dyn Painter, from: [f32; 2], across: bool, len: f32| {
            let mut at = 0.0;
            while at < len {
                let (dx, dy) = if across { (at, 0.0) } else { (0.0, at) };
                p.fill_rect(
                    (from[0] + dx).round(),
                    (from[1] + dy).round(),
                    1.0,
                    1.0,
                    TEXT,
                );
                at += 2.0;
            }
        };
        for c in 1..cols {
            dots(p, [r[0] + c as f32 * w, r[1]], false, r[3]);
        }
        for l in 1..rows {
            dots(p, [r[0], r[1] + l as f32 * h], true, r[2]);
        }
        let style = TextStyle {
            size: self.px(8.0),
            bold: false,
        };
        let m = self.px(5.0);
        for (row, col) in (0..rows).flat_map(|l| (0..cols).map(move |c| (l, c))) {
            let (x, y) = (r[0] + col as f32 * w, r[1] + row as f32 * h);
            if self.cut_marks {
                for (cx, sx) in [(x + 2.0, 1.0), (x + w - 2.0, -1.0)] {
                    for (cy, sy) in [(y + 2.0, 1.0), (y + h - 2.0, -1.0)] {
                        let corner = [
                            PathSeg::M(cx + sx * m, cy),
                            PathSeg::L(cx, cy),
                            PathSeg::L(cx, cy + sy * m),
                        ];
                        p.path(&corner, None, Some((TEXT, 1.0)));
                    }
                }
            }
            if self.labels {
                let label = s
                    .get("pdfPrint.tileLabel")
                    .replace("{{page}}", &(page + 1).to_string())
                    .replace("{{row}}", &(row + 1).to_string())
                    .replace("{{col}}", &(col + 1).to_string());
                p.text(&label, x + m, y + m / 2.0, style, TEXT);
            }
        }
    }

    /// First item of the Orientation list: "Auto portrait/landscape" only with Scale.
    pub(super) fn first_orientation33(&self) -> usize {
        usize::from(self.handling != Handling::Scale)
    }

    fn one_sided33(&self) -> bool {
        self.known_paper31().is_some_and(|p| p.one_sided)
    }

    /// "Print on both sides of paper" can be changed.
    pub(super) fn sides_free33(&self) -> bool {
        !self.one_sided33() && matches!(self.handling, Handling::Scale | Handling::Multiple)
    }

    /// The edge to flip on can be changed: the reader leaves it open for a booklet.
    pub(super) fn flips_free33(&self) -> bool {
        self.duplex
            && (self.sides_free33()
                || !self.editor && !self.one_sided33() && self.handling == Handling::Booklet)
    }

    /// Another Print Handling was chosen.
    pub(super) fn handled33(&mut self, h: Handling) {
        let was = std::mem::replace(&mut self.handling, h);
        if was == h {
            return;
        }
        if h == Handling::Scale {
            if std::mem::take(&mut self.auto_left33) && self.orientation == Orientation::Portrait {
                self.orientation = Orientation::Auto;
            }
        } else if self.orientation == Orientation::Auto {
            self.orientation = Orientation::Portrait;
            self.auto_left33 = true;
        }
        if was == Handling::Booklet {
            if let Some(d) = self.sides_before33.take() {
                self.duplex = d;
            }
        }
        if h == Handling::Booklet {
            if !self.editor {
                self.sides_before33 = Some(self.duplex);
                self.duplex = !self.one_sided33();
            }
            if self.duplex {
                self.flip_long = false;
            }
        }
    }

    /// The chosen printer's abilities are known: it starts with its own way of collating, and a
    /// one-sided printer does not print on both sides.
    pub(super) fn printer_known33(&mut self) {
        let Some(p) = self.known_paper31() else {
            return;
        };
        self.collate = !p.uncollated;
        if p.one_sided {
            self.duplex = false;
            self.sides_before33 = self.sides_before33.map(|_| false);
        } else if self.handling == Handling::Booklet && !self.editor {
            self.duplex = true;
        }
    }

    /// The dot of the chosen one of two options that cannot be changed.
    pub(super) fn grey_dot33(&self, p: &mut dyn Painter, r: [f32; 4]) {
        let d = self.px(12.8);
        let (cx, cy) = (r[0] + d / 2.0 + 1.0, r[1] + r[3] / 2.0);
        p.path(&circle(cx, cy, d / 4.0), Some(GREY_DOT), None);
    }

    /// Place of the sign beside the sample of page ranges.
    pub(super) fn place_info33(&mut self) {
        let t = self.rect(Part::PagesText);
        let side = self.px(14.0);
        let at = [
            t[0] + self.px(116.0),
            t[1] + t[3] + self.px(8.0),
            side,
            side,
        ];
        self.parts.push((Part::Info, at));
    }

    /// The sign: a ring with an "i".
    pub(super) fn paint_info33(&self, p: &mut dyn Painter) {
        let r = self.rect(Part::Info);
        let (cx, cy, k) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0, r[2] / 14.0);
        let line = (1.2 * k).max(1.0);
        p.path(
            &circle(cx, cy, r[2] / 2.0 - line / 2.0),
            None,
            Some((FOCUS, line)),
        );
        p.path(&circle(cx, cy - 3.2 * k, 0.9 * k), Some(FOCUS), None);
        p.path(
            &[PathSeg::M(cx, cy - 1.0 * k), PathSeg::L(cx, cy + 3.8 * k)],
            None,
            Some((FOCUS, line * 1.2)),
        );
    }

    /// What can be typed as a page range, while the pointer is on the sign.
    pub(super) fn paint_hint33(&self, p: &mut dyn Painter, s: &Strings) {
        if self.hover != Some(Part::Info) || self.drop.is_some() {
            return;
        }
        let lines: Vec<&str> = HINTS
            .iter()
            .take(if self.names.is_empty() { 2 } else { 3 })
            .map(|k| s.get(k))
            .collect();
        let (r, pad, row) = (self.rect(Part::Info), self.px(8.0), self.px(18.0));
        let widest = lines
            .iter()
            .map(|l| l.chars().count() as f32 * self.style().size * 0.53)
            .fold(0.0, f32::max);
        let (w, h) = (widest + 2.0 * pad, row * lines.len() as f32 + pad);
        let x = r[0].min(self.frame[0] + self.frame[2] - w - pad);
        let y = r[1] + r[3] + self.px(4.0);
        p.fill_rect(x, y, w, h, GROUP);
        p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, WHITE);
        for (k, l) in lines.iter().enumerate() {
            let at = [x, y + pad / 2.0 + k as f32 * row, w, row];
            self.text_in(p, l, at, pad, TEXT);
        }
    }
}

#[cfg(test)]
#[path = "reader_print33_tests.rs"]
mod tests;
