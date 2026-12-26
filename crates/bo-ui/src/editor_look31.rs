//! What the palette and the opacity slider of the Format pane tell assistive technology
//! (round 31, a child of `editor_format16`).
use super::Pop;
use crate::editor_panes31::{item31, unlike31, with31};
use crate::editor_window::EditorWindow;
use crate::{AccessItem, AccessRole};

impl EditorWindow {
    /// The elements of the open palette or slider.
    pub(crate) fn pop_items31(&self) -> Option<Vec<AccessItem>> {
        let (pop, r) = self.f16.pop?;
        let kind = self.look_kind16()?;
        let (colour, opacity) = self.look16(kind);
        let mut out = Vec::new();
        if matches!(pop, Pop::Slider { .. }) {
            let name = with31(&self.t("pdfEditor.opacity"), &format!("{opacity}%"));
            for (k, (id, way)) in [("less", "a11yDown"), ("more", "a11yUp")]
                .into_iter()
                .enumerate()
            {
                let half = r[2] / 2.0;
                let b = [r[0] + if k == 0 { 0.0 } else { half }, r[1], half, r[3]];
                let name = self.r.state31(&name, &format!("pdfEditor31.{way}"));
                out.push(item31(format!("look:{id}"), name, AccessRole::Button, b));
            }
            out.push(item31("over".into(), name, AccessRole::Window, r));
            return Some(out);
        }
        let now = if self.k18.fill {
            self.k18.shown.look.fill
        } else {
            Some(colour)
        };
        let auto = if self.k18.fill {
            self.t("pdfEditor18.noColor")
        } else {
            self.t("pdfEditor16.automatic")
        };
        let b = self.automatic16(r);
        out.push(item31("look:auto".into(), auto, AccessRole::Button, b));
        let label = self.t("pdfDraw.color");
        for (b, c) in self.palette16(r) {
            let hex = self.colour31(Some(c));
            let name = with31(&label, &hex);
            let mut i = item31(format!("look:{hex}"), name, AccessRole::Button, b);
            i.selected = now == Some(c);
            out.push(i);
        }
        let more = self.t("pdfEditor17.moreColors");
        let more = more.trim_end_matches(['.', '…']).to_owned();
        let top = r[1] + self.px16(184.0) + 1.0;
        let b = [r[0], top, r[2], r[1] + r[3] - top];
        out.push(item31("look:own".into(), more, AccessRole::Button, b));
        unlike31(&mut out);
        out.push(item31("over".into(), label, AccessRole::Window, r));
        Some(out)
    }
}
