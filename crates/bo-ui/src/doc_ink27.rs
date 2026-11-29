//! Insert › Equation › Ink Equation (BlueDoc round 27): a writing pad laid out as the
//! reference's math input window — a preview strip at the top, a lined writing area, Write /
//! Erase / Clear and Insert / Cancel. BlueDoc has no handwriting recognition yet: the preview
//! says so, and Insert puts a new equation at the caret to type the formula in (the only
//! placeholder of the round, docs/ui/REPORT.md "Vòng 27"). The strokes are BlueOffice's own
//! drawing, nothing is sent anywhere.
use crate::{Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

/// The pad's state.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct InkPad {
    /// Strokes in pad coordinates (logical px from the writing area's top-left).
    pub(crate) strokes: Vec<Vec<(f32, f32)>>,
    /// Erase instead of write.
    pub(crate) erase: bool,
    /// A stroke is being drawn.
    drawing: bool,
}

/// What a press on the pad asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PadOut {
    None,
    Redraw,
    Insert,
    Close,
}

/// Size of the pad (logical px).
pub(crate) const SIZE: (f32, f32) = (620.0, 430.0);
/// Buttons: (id, label key, English) left to right at the bottom.
const BUTTONS: [(&str, &str, &str); 5] = [
    ("write", "doc27.inkWrite", "Write"),
    ("erase", "doc27.inkErase", "Erase"),
    ("clear", "doc27.inkClear", "Clear"),
    ("insert", "doc27.inkInsert", "Insert"),
    ("cancel", "doc27.inkCancel", "Cancel"),
];

impl InkPad {
    /// The pad's window rectangle in a `w` × `h` window at `scale`.
    pub(crate) fn rect(w: f32, h: f32, scale: f32) -> [f32; 4] {
        let (pw, ph) = (SIZE.0 * scale, SIZE.1 * scale);
        [
            ((w - pw) / 2.0).round(),
            ((h - ph) / 2.0).round(),
            pw.round(),
            ph.round(),
        ]
    }

    /// The writing area inside pad rectangle `r`.
    fn area(r: [f32; 4], k: f32) -> [f32; 4] {
        [
            r[0] + 16.0 * k,
            r[1] + 112.0 * k,
            r[2] - 32.0 * k,
            r[3] - 112.0 * k - 64.0 * k,
        ]
    }

    fn button(r: [f32; 4], k: f32, i: usize) -> [f32; 4] {
        let w = 92.0 * k;
        let y = r[1] + r[3] - 48.0 * k;
        #[allow(clippy::cast_precision_loss)]
        let x = if i < 3 {
            r[0] + 16.0 * k + (w + 8.0 * k) * i as f32
        } else {
            r[0] + r[2] - 16.0 * k - (w + 8.0 * k) * (5 - i) as f32 + 8.0 * k
        };
        [x.round(), y.round(), w.round(), (30.0 * k).round()]
    }

    /// A press at (x, y) window px.
    pub(crate) fn press(&mut self, r: [f32; 4], k: f32, x: f32, y: f32) -> PadOut {
        let inr = |b: [f32; 4]| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3];
        for (i, (id, ..)) in BUTTONS.iter().enumerate() {
            if inr(Self::button(r, k, i)) {
                return match *id {
                    "write" => {
                        self.erase = false;
                        PadOut::Redraw
                    }
                    "erase" => {
                        self.erase = true;
                        PadOut::Redraw
                    }
                    "clear" => {
                        self.strokes.clear();
                        PadOut::Redraw
                    }
                    "insert" => PadOut::Insert,
                    _ => PadOut::Close,
                };
            }
        }
        let a = Self::area(r, k);
        if inr(a) {
            let p = ((x - a[0]) / k, (y - a[1]) / k);
            if self.erase {
                self.erase_at(p);
            } else {
                self.strokes.push(vec![p]);
                self.drawing = true;
            }
            return PadOut::Redraw;
        }
        PadOut::None
    }

    /// The pointer moved with the button down.
    pub(crate) fn drag(&mut self, r: [f32; 4], k: f32, x: f32, y: f32) -> bool {
        let a = Self::area(r, k);
        let p = (
            ((x - a[0]) / k).clamp(0.0, a[2] / k),
            ((y - a[1]) / k).clamp(0.0, a[3] / k),
        );
        if self.erase {
            return self.erase_at(p);
        }
        if !self.drawing {
            return false;
        }
        if let Some(s) = self.strokes.last_mut() {
            s.push(p);
            return true;
        }
        false
    }

    pub(crate) fn release(&mut self) {
        self.drawing = false;
    }

    /// Erase the strokes passing near `p` (8 px).
    fn erase_at(&mut self, p: (f32, f32)) -> bool {
        let n = self.strokes.len();
        self.strokes.retain(|s| {
            !s.iter()
                .any(|q| (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2) < 64.0)
        });
        n != self.strokes.len()
    }

    /// Paint the pad in rectangle `r`; `t` translates (key, English).
    pub(crate) fn paint(
        &self,
        p: &mut dyn Painter,
        r: [f32; 4],
        k: f32,
        t: &dyn Fn(&str, &str) -> String,
    ) {
        let [x, y, w, h] = r;
        let edge = Rgba(0x8A, 0x8A, 0x8A, 255);
        let ink = Rgba(0x26, 0x26, 0x26, 255);
        let grey = Rgba(0x60, 0x60, 0x60, 255);
        // Shadow, frame, face.
        p.fill_rect(x + 3.0 * k, y + 3.0 * k, w, h, Rgba(0, 0, 0, 40));
        p.fill_rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, edge);
        p.fill_rect(x, y, w, h, Rgba(0xF3, 0xF3, 0xF3, 255));
        let st = TextStyle {
            size: (12.0 * k).round(),
            bold: false,
        };
        p.text(
            &t("doc27.inkTitle", "Ink Equation"),
            x + 12.0 * k,
            y + 8.0 * k,
            st,
            ink,
        );
        // The preview strip: what recognition would show, and the message.
        let pv = [x + 16.0 * k, y + 36.0 * k, w - 32.0 * k, 64.0 * k];
        p.fill_rect(pv[0] - 1.0, pv[1] - 1.0, pv[2] + 2.0, pv[3] + 2.0, edge);
        p.fill_rect(pv[0], pv[1], pv[2], pv[3], Rgba(0xFF, 0xFF, 0xFF, 255));
        p.text(
            &t(
                "doc27.inkNoRecognition",
                "Handwriting recognition is not available in BlueDoc yet.",
            ),
            pv[0] + 10.0 * k,
            pv[1] + 10.0 * k,
            TextStyle {
                size: st.size,
                bold: true,
            },
            ink,
        );
        p.text(
            &t(
                "doc27.inkHint",
                "Write here as a sketch; Insert adds an equation to type it in.",
            ),
            pv[0] + 10.0 * k,
            pv[1] + 34.0 * k,
            st,
            grey,
        );
        // The writing area: white, faint ruled lines, the strokes.
        let a = Self::area(r, k);
        p.fill_rect(a[0] - 1.0, a[1] - 1.0, a[2] + 2.0, a[3] + 2.0, edge);
        p.fill_rect(a[0], a[1], a[2], a[3], Rgba(0xFF, 0xFF, 0xFF, 255));
        let mut ly = a[1] + 48.0 * k;
        while ly < a[1] + a[3] - 4.0 * k {
            p.fill_rect(
                a[0] + 12.0 * k,
                ly.round(),
                a[2] - 24.0 * k,
                1.0,
                Rgba(0xE4, 0xE4, 0xE4, 255),
            );
            ly += 48.0 * k;
        }
        p.push_clip(a[0], a[1], a[2], a[3]);
        let pen = Rgba(0x1F, 0x3A, 0x7A, 255);
        for s in &self.strokes {
            let segs: Vec<PathSeg> = s
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let (px, py) = (a[0] + q.0 * k, a[1] + q.1 * k);
                    if i == 0 {
                        PathSeg::M(px, py)
                    } else {
                        PathSeg::L(px, py)
                    }
                })
                .collect();
            if segs.len() == 1 {
                if let Some(q) = s.first() {
                    let (px, py) = (a[0] + q.0 * k, a[1] + q.1 * k);
                    p.fill_rect(px - k, py - k, 2.0 * k, 2.0 * k, pen);
                }
                continue;
            }
            p.path(&segs, None, Some((pen, 2.0 * k)));
        }
        p.pop_clip();
        // Buttons; the chosen tool framed in the accent.
        for (i, (id, key, en)) in BUTTONS.iter().enumerate() {
            let b = Self::button(r, k, i);
            let on = (*id == "write" && !self.erase) || (*id == "erase" && self.erase);
            let frame = if on {
                Rgba(0x00, 0x5F, 0xB8, 255)
            } else {
                Rgba(0xAD, 0xAD, 0xAD, 255)
            };
            p.fill_rect(b[0], b[1], b[2], b[3], frame);
            p.fill_rect(
                b[0] + 1.0,
                b[1] + 1.0,
                b[2] - 2.0,
                b[3] - 2.0,
                if on {
                    Rgba(0xE5, 0xF1, 0xFB, 255)
                } else {
                    Rgba(0xFD, 0xFD, 0xFD, 255)
                },
            );
            let label = t(key, en);
            #[allow(clippy::cast_precision_loss)]
            let tw = label.chars().count() as f32 * st.size * 0.5;
            p.text(
                &label,
                (b[0] + (b[2] - tw) / 2.0).round(),
                (b[1] + (b[3] - st.size * 1.33) / 2.0).round(),
                st,
                ink,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_draws_erases_and_clears() {
        let r = InkPad::rect(1200.0, 900.0, 1.0);
        let mut pad = InkPad::default();
        let a = InkPad::area(r, 1.0);
        assert_eq!(pad.press(r, 1.0, a[0] + 20.0, a[1] + 20.0), PadOut::Redraw);
        assert!(pad.drag(r, 1.0, a[0] + 60.0, a[1] + 40.0));
        pad.release();
        assert_eq!(pad.strokes.len(), 1);
        assert_eq!(pad.strokes[0].len(), 2);
        let e = InkPad::button(r, 1.0, 1);
        pad.press(r, 1.0, e[0] + 2.0, e[1] + 2.0);
        assert!(pad.erase);
        pad.press(r, 1.0, a[0] + 20.0, a[1] + 20.0);
        assert_eq!(pad.strokes.len(), 0);
        let ins = InkPad::button(r, 1.0, 3);
        assert_eq!(
            pad.press(r, 1.0, ins[0] + 2.0, ins[1] + 2.0),
            PadOut::Insert
        );
        let c = InkPad::button(r, 1.0, 4);
        assert_eq!(pad.press(r, 1.0, c[0] + 2.0, c[1] + 2.0), PadOut::Close);
    }
}
