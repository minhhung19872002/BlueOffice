//! The calculator's paper tape as a comment (BlueEditor's Accounting Calculator › To PDF): a
//! stamp annotation (ISO 32000-1 §12.5.6.12) with a pale yellow sheet, one row per entry.
//! The text is drawn as outlines so it looks the same everywhere; `/Contents` holds it as text.
use crate::stamps12::{n, outlined, Label};
use crate::PdfDocument;
use std::fmt::Write as _;

/// A row of the tape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TapeLine {
    /// Row number, or empty.
    pub number: String,
    /// Comment.
    pub text: String,
    /// Amount as shown.
    pub amount: String,
    /// Operator.
    pub op: String,
    /// Ink.
    pub color: [u8; 3],
}

const SIZE: f32 = 9.0;
const ROW: f32 = 12.0;
const PAD: f32 = 9.0;

impl PdfDocument {
    /// Put a tape on `page` with its left edge at `at.0` and its middle at `at.1` (page points,
    /// origin top left), moved and scaled to stay on the page; one undo step. Returns its box.
    ///
    /// # Errors
    /// When the page is missing or the document is encrypted without its password.
    pub fn add_tape(
        &mut self,
        page: usize,
        at: (f32, f32),
        title: &str,
        lines: &[TapeLine],
        foot: &str,
        author: &str,
    ) -> Result<[f32; 4], String> {
        if self.doc.is_encrypted() && self.doc.encryption_state.is_none() {
            return Err("comments cannot be added to an encrypted document".into());
        }
        let info = self.pages.get(page).ok_or("no such page")?;
        let (pw, ph) = (info.width, info.height);
        let width = |s: &str| outlined(s, SIZE, 0.0, 0.0).1;
        let widest =
            |f: fn(&TapeLine) -> &str| lines.iter().map(|l| width(f(l))).fold(0.0, f32::max);
        let numbers = widest(|l| &l.number).max(12.0);
        let texts = widest(|l| &l.text).max(60.0);
        let amounts = widest(|l| &l.amount).max(36.0);
        let ops = widest(|l| &l.op).max(8.0);
        let gap = 7.0;
        let w = (numbers + texts + amounts + ops + 3.0 * gap)
            .max(width(title))
            .max(width(foot))
            + 2.0 * PAD;
        let head = if title.is_empty() { 0.0 } else { ROW * 1.5 };
        let tail = if foot.is_empty() { 0.0 } else { ROW * 1.5 };
        let h = head + tail + ROW * lines.len() as f32 + 2.0 * PAD;
        let mut s = String::new();
        let k = (pw * 0.96 / w).min(ph * 0.96 / h).min(1.0);
        let _ = write!(
            s,
            "{k:.4} 0 0 {k:.4} 0 0 cm 1 1 0.73 rg 0 0 0 RG 1 w 0.5 0.5 {} {} re B ",
            n(w - 1.0),
            n(h - 1.0)
        );
        let mut put = |t: &str, x: f32, y: f32, color: [u8; 3]| {
            if t.is_empty() {
                return;
            }
            let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
            let _ = write!(
                s,
                "{} {} {} rg {}f ",
                n(r),
                n(g),
                n(b),
                outlined(t, SIZE, x, y).0
            );
        };
        let mut y = h - PAD - SIZE;
        if !title.is_empty() {
            put(title, PAD, y, [0; 3]);
            y -= head;
        }
        let right = w - PAD;
        let mut contents = String::new();
        if !title.is_empty() {
            contents = format!("{title}\n");
        }
        for l in lines {
            put(&l.number, PAD, y, l.color);
            put(&l.text, PAD + numbers + gap, y, l.color);
            let a = right - ops - gap - width(&l.amount);
            put(&l.amount, a, y, l.color);
            put(&l.op, right - ops, y, l.color);
            y -= ROW;
            let row = [&l.number, &l.text, &l.amount, &l.op];
            let row: Vec<&str> = row
                .into_iter()
                .map(String::as_str)
                .filter(|t| !t.is_empty())
                .collect();
            contents += &row.join("\t");
            contents.push('\n');
        }
        if !foot.is_empty() {
            put(foot, PAD, y - ROW * 0.5, [0; 3]);
            contents += foot;
        }
        let (w, h) = (w * k, h * k);
        let x = at.0.min(pw - w).max(0.0);
        let y = (at.1 - h / 2.0).min(ph - h).max(0.0);
        self.place_drawing(
            page,
            [x, y],
            [w, h],
            s,
            &Label {
                name: "Tape",
                contents: contents.trim_end(),
                color: [1.0, 1.0, 0.73],
                author,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::build_pdf;
    use crate::{standard_fonts, RenderOptions};

    fn row(text: &str, amount: &str, op: &str) -> TapeLine {
        TapeLine {
            number: "1".into(),
            text: text.into(),
            amount: amount.into(),
            op: op.into(),
            color: [0; 3],
        }
    }

    #[test]
    fn a_tape_is_drawn_kept_on_the_page_and_saved() {
        let pdf = build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>",
        ]);
        let mut doc = PdfDocument::open(pdf, standard_fonts()).expect("opens");
        let lines = vec![row("Tiền thuê", "12.00", "+"); 3];
        let r = doc
            .add_tape(0, (290.0, 100.0), "Tháng 12", &lines, "2026-12-22", "me")
            .expect("tape");
        assert!(r[0] > 0.0 && r[2] <= 300.0, "{r:?}");
        assert!((f32::midpoint(r[1], r[3]) - 100.0).abs() < 0.5);
        // A long tape shrinks to the page.
        let long = vec![row("", "1.00", "+"); 80];
        let r = doc
            .add_tape(0, (10.0, 100.0), "", &long, "", "me")
            .expect("tape");
        assert!(r[1] >= 0.0 && r[3] <= 200.0, "{r:?}");
        let page = doc.render(0, RenderOptions::default()).expect("renders");
        assert!(page.list.commands.len() > 10);
        let saved = doc.save().expect("saves");
        let again = PdfDocument::open(saved, standard_fonts()).expect("reopens");
        let a = again.annotations();
        assert_eq!(a.len(), 2);
        assert!(a[0].contents.contains("Tiền thuê\t12.00\t+"));
        assert!(a[0].contents.ends_with("2026-12-22"));
    }
}
