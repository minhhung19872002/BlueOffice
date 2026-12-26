//! What More Colors tells assistive technology (round 31, a child of `editor_colors17`). The
//! field and the bar of Custom need a pointer: the three numbers do the same.
use super::{Colors17, Hit};
use crate::editor_panes31::{item31, unlike31, with31};
use crate::{AccessItem, AccessRole};

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

impl Colors17 {
    pub(crate) fn items31(&self, t: &dyn Fn(&str) -> String) -> Vec<AccessItem> {
        let mut out = Vec::with_capacity(self.hits.len());
        for (r, hit) in &self.hits {
            let mut role = AccessRole::Button;
            let mut on = false;
            let (key, name) = match hit {
                Hit::Tab(i) => {
                    role = AccessRole::Tab;
                    on = *i == self.tab;
                    let name = ["pdfEditor17.standardTab", "pdfEditor17.customTab"];
                    (format!("colour:tab{i}"), t(name[(*i).min(1)]))
                }
                Hit::Colour(c) => {
                    on = *c == self.new;
                    let name = with31(&t("pdfDraw.color"), &hex(*c));
                    (format!("colour:{}", hex(*c)), name)
                }
                Hit::Field | Hit::Bar => continue,
                Hit::Number(i) => {
                    role = AccessRole::Edit;
                    let label = ["pdfEditor17.red", "pdfEditor17.green", "pdfEditor17.blue"];
                    let text = match &self.typing {
                        Some((k, s)) if k == i && !s.is_empty() => s.clone(),
                        _ => self.new[*i].to_string(),
                    };
                    let label = t(label[*i]);
                    let name = with31(label.trim_end_matches(':'), &text);
                    (format!("colour:number{i}"), name)
                }
                Hit::Select => {
                    let name = t("pdfEditor18.select");
                    let name = name.trim_end_matches(['.', '…']).to_owned();
                    ("colour:select".into(), name)
                }
                Hit::Ok => ("colour:ok".into(), t("pdfReader.ok")),
                Hit::Cancel => ("colour:cancel".into(), t("pdfReader.cancel")),
            };
            let mut i = item31(key, name, role, *r);
            i.selected = on;
            out.push(i);
        }
        unlike31(&mut out);
        out
    }

    /// The dialog's title with both colours.
    pub(crate) fn title31(&self, t: &dyn Fn(&str) -> String) -> String {
        let (new, was) = (hex(self.new), hex(self.was));
        let new = with31(&t("pdfEditor17.new"), &new);
        let was = with31(&t("pdfEditor17.current"), &was);
        format!("{}. {new}. {was}", t("pdfEditor17.colors"))
    }

    pub(crate) fn focus31(&self) -> String {
        match &self.typing {
            Some((i, _)) => format!("colour:number{i}"),
            None => "over".into(),
        }
    }
}
