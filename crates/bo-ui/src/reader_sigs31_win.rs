//! Fill & Sign › Manage Signatures as a dialog (round 31, a child of `reader_ids25_win`): the
//! saved signatures and initials with a picture of the chosen one, Create Signature / Create
//! Initials, Move Up / Move Down (their order in the ribbon's gallery), Delete and Flatten on
//! Save. Measured on the reference at 125 %: 955 × 634 px. Nothing is kept online.
use super::super::fill11::{fit_box, paint_ink, sig_size, SavedSig};
use super::super::ReaderWindow;
use super::Dlg;
use crate::editor_form8::{button, check, label, Ctl, Form, On, Val};
use crate::Painter;
use bo_pdfread::SignatureInk;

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
        let mut c = vec![
            button(
                "create",
                [16.0, 45.0, 180.0, 35.0],
                t("pdfFill.newSig"),
                On::Always,
            ),
            button(
                "initials",
                [204.0, 45.0, 180.0, 35.0],
                t("pdfFill.newInitials"),
                On::Always,
            ),
            Ctl::ListBox {
                id: "row",
                r: [16.0, 92.0, 360.0, 440.0],
                items: sigs.iter().map(|s| self.sig_name31(s)).collect(),
                on: On::Always,
            },
            Ctl::Frame { r: SHOWN },
            check("flatten", 16.0, 554.0, t("pdfFill.flattenSave")),
        ];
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
            c.push(label(404.0, 312.0, t("pdfRound31.noSignatures")));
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

    /// The chosen signature in its box, over the dialog.
    pub(super) fn paint_sigs31(&self, p: &mut dyn Painter) {
        let Some((f, Dlg::Sigs31)) = self.ids25.dlg.last() else {
            return;
        };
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
