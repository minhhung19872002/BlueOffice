//! Print dialog, round 32: BlueEditor's arrangement of it (the preview at the left, measured on
//! the reference editor at 125 %: 1335 × 805 px), its paper orientation following the pages, and
//! page ranges written with the document's page labels ("i - 748") in both apps.
use super::{Handling, Orientation, Part, PrintDialog, Range, TEXT};
use crate::{Painter, Strings};

/// Groups of the dialog, in units (125 % pixels / 1.25) from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group32 {
    Top,
    Range,
    Handling,
    Sides,
    Orientation,
    What,
    Output,
    Preview,
}

/// Size of the editor's dialog in units.
pub(super) const EDITOR: (f32, f32) = (1068.0, 644.0);
/// Where the controls of Print Handling move from their place in the reader's dialog.
const HANDLING: (f32, f32) = (342.4, -54.8);

impl PrintDialog {
    /// BlueEditor's arrangement. Its orientation starts with "Auto portrait/landscape".
    pub(crate) fn for_editor(&mut self) {
        self.editor = true;
        self.orientation = Orientation::Auto;
    }

    /// The document's page labels, one per page. Ranges are shown and typed with them when each
    /// names one page only; otherwise with the pages' numbers.
    pub fn set_page_labels(&mut self, names: Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        let plain = names
            .iter()
            .enumerate()
            .all(|(i, n)| *n == (i + 1).to_string());
        let clear = names.iter().all(|n| {
            !n.trim().is_empty() && !n.contains([',', ';']) && seen.insert(n.trim().to_lowercase())
        });
        if plain || !clear || names.len() != self.count {
            return;
        }
        if let (Some(a), Some(b)) = (names.first(), names.last()) {
            self.pages_text = format!("{a} - {b}").chars().collect();
        }
        self.names = names;
    }

    /// `text` (page numbers) as it is typed in this document: with labels when it has them.
    pub(super) fn with_labels(&self, text: &str) -> String {
        if self.names.is_empty() {
            return text.to_owned();
        }
        let name = |s: &str| {
            s.trim()
                .parse::<usize>()
                .ok()
                .and_then(|n| self.names.get(n.checked_sub(1)?).cloned())
                .unwrap_or_else(|| s.trim().to_owned())
        };
        text.split(',')
            .map(|part| match part.split_once('-') {
                Some((a, b)) => format!("{} - {}", name(a), name(b)),
                None => name(part),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Characters of a page list: any of a label's when the document has labels.
    pub(super) fn page_char(&self, c: char) -> bool {
        c.is_ascii_digit()
            || matches!(c, ',' | '-' | ' ' | ';')
            || (!self.names.is_empty() && !c.is_control())
    }

    /// The pages of the Pages box.
    pub(super) fn typed_pages(&self) -> Vec<usize> {
        let text: String = self.pages_text.iter().collect();
        if self.names.is_empty() {
            return super::parse_pages(&text, self.count);
        }
        parse_labels(&text, &self.names)
    }

    /// Auto-Rotate is part of "Auto portrait/landscape": ticked and grey in the editor.
    pub(super) fn rotate_fixed(&self) -> bool {
        self.editor && self.orientation == Orientation::Auto && self.handling != Handling::Tile
    }

    /// Whether pages are turned to the paper.
    pub(super) fn rotates(&self) -> bool {
        self.rotate || self.rotate_fixed()
    }

    /// The frame of a group.
    pub(super) fn group_rect(&self, g: Group32) -> [f32; 4] {
        if self.editor {
            return match g {
                Group32::Top => [16.8, 33.6, 1033.6, 83.2],
                Group32::Preview => [16.8, 128.0, 336.0, 459.2],
                Group32::Range => [358.4, 125.6, 412.8, 203.2],
                Group32::Handling => [358.4, 344.0, 412.8, 243.2],
                Group32::Sides => [778.4, 128.0, 272.0, 200.8],
                Group32::Orientation => [778.4, 344.0, 272.0, 72.8],
                Group32::What => [778.4, 429.6, 272.0, 84.8],
                Group32::Output => [778.4, 529.6, 272.0, 57.6],
            };
        }
        match g {
            Group32::Top => [17.0, 35.0, 781.0, 81.0],
            Group32::Range => [17.0, 132.0, 449.0, 235.0],
            Group32::Handling => [17.0, 386.0, 449.0, 258.0],
            Group32::Sides => [479.0, 132.0, 316.0, 235.0],
            Group32::Orientation => [479.2, 377.6, 316.0, 74.4],
            Group32::What => [479.2, 464.0, 316.0, 108.0],
            Group32::Output => [479.2, 580.0, 316.0, 68.0],
            // Reference: group (1011, 35)–(1508, 813) px at 125 %, a rule above the buttons.
            Group32::Preview => [808.8, 28.0, 397.6, 622.4],
        }
    }

    /// Where the captions of Print Range and Print Handling start (window pixels).
    pub(super) fn caption_x(&self) -> f32 {
        self.frame[0] + if self.editor { self.px(342.4) } else { 0.0 }
    }

    /// Places of the preview's texts in units: Zoom, its value, Document, its value, Paper, its
    /// value, and the rule.
    pub(super) fn preview_places(&self) -> [[f32; 2]; 7] {
        if self.editor {
            [
                [24.8, 141.6],
                [124.0, 141.6],
                [24.8, 164.0],
                [122.4, 164.0],
                [24.8, 184.0],
                [122.4, 184.0],
                [20.8, 468.8],
            ]
        } else {
            [
                [816.8, 53.6],
                [894.4, 53.6],
                [816.8, 76.0],
                [891.2, 76.0],
                [1000.8, 76.0],
                [1060.8, 76.0],
                [808.8, 598.4],
            ]
        }
    }

    /// Move the controls from their places in the reader's dialog to the editor's.
    pub(super) fn place_editor(&mut self) {
        let (s, f) = (self.scale, self.frame);
        for (part, r) in &mut self.parts {
            let to = match *part {
                Part::Close => [1032.0, 0.0, 36.0, 26.0],
                Part::Printer => [100.8, 42.4, 347.2, 26.4],
                Part::Properties => [465.6, 42.4, 98.4, 26.4],
                Part::Advanced => [585.6, 42.4, 98.4, 26.4],
                Part::Copies => [100.8, 76.0, 52.0, 27.2],
                Part::CopiesUp => [152.8, 76.0, 17.6, 13.6],
                Part::CopiesDown => [152.8, 89.6, 17.6, 13.6],
                Part::Collate => [177.6, 80.0, 100.0, 20.0],
                Part::Gray => [368.0, 77.6, 180.0, 20.0],
                Part::AsImage => [624.0, 77.6, 160.0, 20.0],
                Part::Bleed => [864.0, 77.6, 140.0, 20.0],
                Part::Range(Range::View) => [369.6, 137.6, 200.0, 20.0],
                Part::Range(Range::Current) => [369.6, 161.6, 200.0, 20.0],
                Part::Range(Range::All) => [369.6, 185.6, 200.0, 20.0],
                Part::Range(Range::Pages) => [369.6, 209.6, 80.0, 20.0],
                Part::PagesText => [460.8, 209.6, 224.0, 28.0],
                Part::Subset => [460.8, 272.0, 172.0, 26.4],
                Part::Reverse => [369.6, 300.0, 200.0, 20.0],
                Part::Duplex => [789.6, 137.6, 250.0, 20.0],
                Part::Flip(true) => [808.8, 165.6, 230.0, 20.0],
                Part::Flip(false) => [808.8, 193.6, 230.0, 20.0],
                Part::Rotate => [789.6, 220.0, 200.0, 20.0],
                Part::Center => [789.6, 248.0, 200.0, 20.0],
                Part::Orientation => [792.8, 372.0, 220.0, 26.4],
                Part::What => [792.8, 445.6, 220.0, 26.4],
                Part::Summarize => [793.6, 476.8, 166.4, 26.4],
                Part::Overprint => [789.6, 552.0, 240.0, 20.0],
                Part::PageSetting => [17.6, 600.8, 98.4, 26.4],
                Part::Ok => [839.2, 598.4, 96.0, 28.8],
                Part::Cancel => [951.2, 598.4, 96.0, 28.8],
                Part::PrevPage => [34.4, 508.8, 36.8, 24.8],
                Part::NextPage => [289.6, 508.8, 36.8, 24.8],
                Part::Slider => [104.8, 509.6, 149.6, 24.0],
                Part::Handling(h) => {
                    let k = match h {
                        Handling::Scale => 0.0,
                        Handling::Tile => 1.0,
                        Handling::Multiple => 2.0,
                        Handling::Booklet => 3.0,
                    };
                    [363.2 + k * 102.0, 358.4, 98.4, 40.8]
                }
                _ => {
                    // Print Handling's own controls keep their arrangement.
                    r[0] += HANDLING.0 * s;
                    r[1] += HANDLING.1 * s;
                    continue;
                }
            };
            *r = [f[0] + to[0] * s, f[1] + to[1] * s, to[2] * s, to[3] * s];
        }
        self.preview_rect = [f[0] + 24.0 * s, f[1] + 209.6 * s, 324.0 * s, 248.0 * s];
    }

    /// "Page n of m": beside the page buttons, or under the editor's slider.
    pub(super) fn paint_page_of(&self, p: &mut dyn Painter, text: &str) {
        let r = self.rect(Part::NextPage);
        if self.editor {
            let w = text.chars().count() as f32 * self.style().size * 0.5;
            let mid = self.frame[0] + 176.0 * self.scale;
            let row = [
                mid - w / 2.0,
                self.frame[1] + 532.0 * self.scale,
                w,
                self.px(20.0),
            ];
            self.text_in(p, text, row, 0.0, TEXT);
        } else {
            self.text_in(p, text, [r[0] + r[2], r[1], 0.0, r[3]], self.px(48.0), TEXT);
        }
    }

    /// The Auto-Rotate box.
    pub(super) fn paint_rotate(&self, p: &mut dyn Painter, s: &Strings) {
        let (r, text) = (self.rect(Part::Rotate), s.get("pdfPrint.autoRotate"));
        if self.handling == Handling::Tile && !self.rotates() {
            self.check_off(p, r, text);
        } else if self.handling == Handling::Tile || self.rotate_fixed() {
            self.check_grey_on14(p, r, text);
        } else {
            self.check(p, r, self.rotate, text);
        }
    }
}

/// Page indices of a list of labels and ranges of them ("i-iv, 5, 10 -"). A name that is no
/// label is read as the page's number.
pub(super) fn parse_labels(text: &str, names: &[String]) -> Vec<usize> {
    let page = |s: &str| {
        let s = s.trim();
        names
            .iter()
            .position(|n| n.trim() == s)
            .or_else(|| {
                let l = s.to_lowercase();
                names.iter().position(|n| n.trim().to_lowercase() == l)
            })
            .or_else(|| {
                s.parse::<usize>()
                    .ok()
                    .filter(|n| (1..=names.len()).contains(n))
                    .map(|n| n - 1)
            })
    };
    let mut out = Vec::new();
    for part in text.split([',', ';']).map(str::trim) {
        if part.is_empty() {
            continue;
        }
        if let Some(i) = page(part) {
            out.push(i);
            continue;
        }
        // Labels may hold hyphens themselves: the first one that leaves two pages divides.
        let range = part.match_indices('-').find_map(|(k, _)| {
            let (a, b) = (part[..k].trim(), part[k + 1..].trim());
            let a = if a.is_empty() { Some(0) } else { page(a) };
            let b = if b.is_empty() {
                names.len().checked_sub(1)
            } else {
                page(b)
            };
            a.zip(b)
        });
        if let Some((a, b)) = range {
            out.extend(a.min(b)..=a.max(b));
        }
    }
    out
}

#[cfg(test)]
#[path = "reader_print32_tests.rs"]
mod tests;
