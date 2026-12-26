//! Fill & Sign › Manage Signatures as a dialog (round 31, a child of `reader_ids25_win`): the
//! saved signatures and initials with a picture of the chosen one, Create Signature / Create
//! Initials, Move Up / Move Down (their order in the ribbon's gallery), Delete and Flatten on
//! Save. Measured on the reference at 125 %: 955 × 634 px. Nothing is kept online.
use super::super::fill11::{fit_box, paint_ink, sig_size, SavedSig};
use super::super::{rounded, ReaderWindow};
use super::Dlg;
use crate::editor_form8::{button, check, label, typed_w, Ctl, Form, On, Val};
use crate::{Painter, TextStyle};
use bo_pdfread::SignatureInk;
use bo_render::{PathSeg, Rgba};

/// Create Signature of the empty dialog (round 32), where the reference has it.
const FIRST: [f32; 4] = [384.0, 392.0, 187.0, 37.0];

/// The box with the chosen signature.
const SHOWN: [f32; 4] = [388.0, 92.0, 551.0, 440.0];

impl ReaderWindow {
    pub(crate) fn open_sigs31(&mut self) {
        let f = self.sigs_form31(0);
        self.push25(f, Dlg::Sigs31);
    }

    fn sig_name31(&self, s: &SavedSig) -> String {
        let name = match &s.ink {
            SignatureInk::Typed { text, .. } => text.clone(),
            SignatureInk::Strokes(_) => self.t("pdfFill.drawn"),
            SignatureInk::Image(_) => self.t("pdfFill.picture"),
            SignatureInk::Shape { .. } => self.t("pdfFill.typedSig"),
        };
        if s.initials {
            format!("{name} ({})", self.t("pdfRound31.initials"))
        } else {
            name
        }
    }

    /// The dialog with signature `sel` chosen (the last one when there are fewer).
    fn sigs_form31(&self, sel: usize) -> Form {
        let sigs = &self.eleven.sigs;
        let n = sigs.len();
        let sel = sel.min(n.saturating_sub(1));
        let when = |on: bool| if on { On::Always } else { On::Never };
        let t = |k: &str| self.t(k);
        let create = if n == 0 {
            FIRST
        } else {
            [16.0, 45.0, 180.0, 35.0]
        };
        let initials = if n == 0 {
            [752.0, 45.0, 187.0, 35.0]
        } else {
            [204.0, 45.0, 180.0, 35.0]
        };
        let mut c = vec![
            button("create", create, t("pdfFill.newSig"), On::Always),
            button("initials", initials, t("pdfFill.newInitials"), On::Always),
            check("flatten", 16.0, 554.0, t("pdfFill.flattenSave")),
        ];
        if n > 0 {
            c.push(Ctl::ListBox {
                id: "row",
                r: [16.0, 92.0, 360.0, 440.0],
                items: sigs.iter().map(|s| self.sig_name31(s)).collect(),
                on: On::Always,
            });
            c.push(Ctl::Frame { r: SHOWN });
        }
        // With one signature there is nothing to move; the ends of the list do nothing.
        for (id, x, key, on) in [
            ("up", 16.0, "pdfRound31.moveUp", n > 1),
            ("down", 144.0, "pdfRound31.moveDown", n > 1),
            ("delete", 272.0, "pdfRound31.delete", n > 0),
        ] {
            c.push(button(id, [x, 582.0, 120.0, 35.0], t(key), when(on)));
        }
        c.push(button(
            "cancel",
            [827.0, 582.0, 112.0, 35.0],
            t("pdfRound31.close"),
            On::Always,
        ));
        if n == 0 {
            c.push(label(16.0, 62.0, t("pdfRound31.noSignatures")));
        }
        let mut f = Form::new(t("pdfFill.manage"), (955.0, 634.0), c);
        f.default = if n == 0 { "create" } else { "cancel" };
        f.set("row", Val::Pick(if n == 0 { 0 } else { sel + 1 }));
        f.set(
            "flatten",
            Val::Pick(usize::from(self.eleven.flatten_on_save)),
        );
        f
    }

    /// The chosen signature.
    fn sig_chosen31(&self) -> Option<usize> {
        let (f, _) = self.ids25.dlg.last()?;
        let k = f.pick("row").checked_sub(1)?;
        (k < self.eleven.sigs.len()).then_some(k)
    }

    /// A button of the dialog, or its closing (`cancel`, already taken away then).
    pub(super) fn sigs_button31(&mut self, id: &str, form: &Form) {
        self.eleven.flatten_on_save = form.pick("flatten") == 1;
        if id == "cancel" {
            return;
        }
        if id == "create" || id == "initials" {
            // The new signature's own dialog; this one is back when it closes.
            self.pop25();
            self.open_sig_dialog11(id == "initials");
            self.eleven.manage31 = true;
            return;
        }
        let Some(k) = self.sig_chosen31() else { return };
        let last = self.eleven.sigs.len() - 1;
        let to = match id {
            "up" if k > 0 => k - 1,
            "down" if k < last => k + 1,
            "delete" => {
                self.eleven.sigs.remove(k);
                k
            }
            _ => return,
        };
        if id != "delete" {
            self.eleven.sigs.swap(k, to);
        }
        // Their places changed: the one being placed is not known by its number any more.
        self.eleven.placing = None;
        self.save_sigs11();
        let f = self.sigs_form31(to);
        if let Some(top) = self.ids25.dlg.last_mut() {
            top.0 = f;
        }
    }

    /// The Create Signature dialog closed (`made`: with OK): back to the list it was opened
    /// from.
    pub(crate) fn sig_dialog_closed31(&mut self, made: bool) {
        if !std::mem::take(&mut self.eleven.manage31) {
            return;
        }
        if made {
            // Chosen in the list, not placed on the page behind it.
            self.eleven.placing = None;
            self.status.clear();
        }
        self.open_sigs31();
    }

    /// The empty dialog: a signing pen over its line (our own drawing) and Create Signature in
    /// the app's colour.
    fn paint_first32(&self, p: &mut dyn Painter, f: &Form) {
        let k = f.frame[2] / f.size.0.max(1.0);
        let at = |x: f32, y: f32| (f.frame[0] + x * k, f.frame[1] + y * k);
        let grey = Rgba(0xCB, 0xCB, 0xCB, 255);
        let line = |pts: &[(f32, f32)], close: bool| {
            let mut v: Vec<PathSeg> = pts
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let (x, y) = at(q.0, q.1);
                    if i == 0 {
                        PathSeg::M(x, y)
                    } else {
                        PathSeg::L(x, y)
                    }
                })
                .collect();
            if close {
                v.push(PathSeg::Z);
            }
            v
        };
        // The barrel, its cap and the nib of a pen leaning to the right.
        p.path(
            &line(
                &[
                    (518.0, 226.0),
                    (541.0, 245.0),
                    (489.0, 308.0),
                    (466.0, 289.0),
                ],
                true,
            ),
            Some(grey),
            None,
        );
        p.path(
            &line(
                &[
                    (523.0, 220.0),
                    (531.0, 210.0),
                    (554.0, 229.0),
                    (546.0, 239.0),
                ],
                true,
            ),
            Some(grey),
            None,
        );
        p.path(
            &line(&[(462.0, 294.0), (485.0, 313.0), (451.0, 329.0)], true),
            Some(grey),
            None,
        );
        // The stroke it has just written: three waves running up to the nib.
        let mut wave = Vec::new();
        for (i, q) in [
            (394.0, 330.0),
            (413.0, 330.0),
            (432.0, 330.0),
            (451.0, 330.0),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y) = at(q.0, q.1);
            if i == 0 {
                wave.push(PathSeg::M(x, y));
            } else {
                let (a, b) = (at(q.0 - 13.0, 300.0), at(q.0 - 6.0, 344.0));
                wave.push(PathSeg::C(a.0, a.1, b.0, b.1, x, y));
            }
        }
        p.path(&wave, None, Some((grey, 6.0 * k)));
        let (x, y) = at(394.0, 352.0);
        p.fill_rect(x, y.round(), 168.0 * k, (8.0 * k).round(), grey);
        // The button over the plain one the form drew: same place, same clicks.
        let (x, y) = at(FIRST[0], FIRST[1]);
        let (w, h) = (FIRST[2] * k, FIRST[3] * k);
        let accent = self.theme.accent;
        p.path(&rounded(x, y, w, h, 6.0 * k), Some(accent), None);
        let style = TextStyle {
            size: (14.4 * k).round(),
            bold: false,
        };
        let text = self.t("pdfFill.newSig");
        let wide = typed_w(&text, style.size);
        p.text(
            &text,
            (x + (w - wide) / 2.0).round(),
            (y + (h - style.size * 1.33) / 2.0).round(),
            style,
            Rgba(255, 255, 255, 255),
        );
    }

    /// The chosen signature in its box, over the dialog.
    pub(super) fn paint_sigs31(&self, p: &mut dyn Painter) {
        let Some((f, Dlg::Sigs31)) = self.ids25.dlg.last() else {
            return;
        };
        if self.eleven.sigs.is_empty() {
            return self.paint_first32(p, f);
        }
        let Some(s) = self.sig_chosen31().and_then(|k| self.eleven.sigs.get(k)) else {
            return;
        };
        let k = f.frame[2] / f.size.0.max(1.0);
        let pad = 24.0;
        let area = [
            f.frame[0] + (SHOWN[0] + pad) * k,
            f.frame[1] + (SHOWN[1] + pad) * k,
            (SHOWN[2] - 2.0 * pad) * k,
            (SHOWN[3] - 2.0 * pad) * k,
        ];
        p.raw_colours(true);
        paint_ink(p, s, fit_box(area, sig_size(s)), 255);
        p.raw_colours(false);
    }
}

#[cfg(test)]
#[path = "reader_sigs31_tests.rs"]
mod tests;
