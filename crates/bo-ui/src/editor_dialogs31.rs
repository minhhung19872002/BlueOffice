//! What the dialogs with a drawing of their own tell assistive technology (round 31): Page
//! Transitions, the colour palette and the opacity slider of the Format pane and its line
//! styles. More Colors and the calculator have theirs beside them (`editor_colors31`,
//! `editor_calc31`).
use crate::editor_panes31::{item31, unlike31, with31};
use crate::editor_trans7::{TransDlg, TransHit};
use crate::editor_window::EditorWindow;
use crate::{AccessItem, AccessRole};

impl EditorWindow {
    pub(crate) fn kind31(&self, name: &str, key: &str) -> String {
        self.r.state31(name, &format!("pdfA11y31.{key}"))
    }

    /// The whole window as the box of a dialog called `key`.
    pub(crate) fn cover31(&self, name: &str) -> AccessItem {
        let (w, h) = self.window_size();
        let rect = [0.0, 0.0, w, h];
        item31("over".into(), name.to_owned(), AccessRole::Window, rect)
    }

    pub(crate) fn trans_items31(&self, d: &TransDlg) -> Vec<AccessItem> {
        let bare = |k: &str| self.t(k).trim_end_matches(':').to_owned();
        let labels = [
            "pdfEditor7.transitionColon",
            "pdfEditor7.directionColon",
            "pdfEditor7.speedColon",
        ];
        let now = [d.kind, d.dir, d.speed];
        let mut out = Vec::new();
        for (r, hit) in &d.hits {
            let mut role = AccessRole::Button;
            let (mut on, mut enabled) = (false, true);
            let (key, name) = match *hit {
                TransHit::Combo(i) => {
                    enabled = i == 0 || d.kind > 0;
                    let v = self.trans_list(d, i).get(now[i]).cloned();
                    let v = v.filter(|_| enabled).unwrap_or_default();
                    let name = self.kind31(&bare(labels[i]), "combo");
                    (format!("trans:combo{i}"), with31(&name, &v))
                }
                TransHit::Item(i, k) => {
                    role = AccessRole::MenuItem;
                    on = now.get(i) == Some(&k);
                    let name = self.trans_list(d, i).get(k).cloned();
                    (format!("trans:item{k}"), name.unwrap_or_default())
                }
                TransHit::Range(k) => {
                    on = d.range == k;
                    let label = [
                        "pdfEditor7.selectedPages",
                        "pdfEditor7.allPages",
                        "pdfEditor7.pagesFrom",
                    ];
                    let mut name = self.t(label[usize::from(k).min(2)]);
                    if k == 2 {
                        let to = self.t("pdfEditor7.to").to_lowercase();
                        name = format!("{name} {} {to} {}", d.from, d.to);
                    }
                    let name = self.kind31(&name, "radio");
                    let state = if on { "checked" } else { "unchecked" };
                    (format!("trans:range{k}"), self.kind31(&name, state))
                }
                TransHit::Spin(i, up) => {
                    enabled = d.range == 2;
                    let (label, v) = if i == 0 {
                        ("pdfEditor7.pagesFrom", d.from)
                    } else {
                        ("pdfEditor7.to", d.to)
                    };
                    let (way, id) = if up {
                        ("a11yUp", "up")
                    } else {
                        ("a11yDown", "down")
                    };
                    let name = with31(&self.t(label), &v.to_string());
                    let name = self.r.state31(&name, &format!("pdfEditor31.{way}"));
                    (format!("trans:{id}{i}"), name)
                }
                TransHit::Ok => ("trans:ok".into(), self.t("pdfReader.ok")),
                TransHit::Cancel => ("trans:cancel".into(), self.t("pdfReader.cancel")),
            };
            let mut i = item31(key, name, role, *r);
            (i.selected, i.enabled) = (on, enabled);
            out.push(i);
        }
        unlike31(&mut out);
        out.push(self.cover31(&self.t("pdfEditor7.transitionsTitle")));
        out
    }
}
