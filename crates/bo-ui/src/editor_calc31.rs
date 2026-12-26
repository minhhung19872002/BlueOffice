//! What the calculator tells assistive technology (round 31, a child of `editor_calc14`): the
//! number shown, the keys by their names, the tools and the rows of the tape.
use super::{inside, keys, Calc, Focus, Rounding, FIT, FLOAT, ROW, SIZE, TAPE_TOP, TOOLS};
use crate::editor_panes31::{item31, with31};
use crate::editor_window::EditorWindow;
use crate::{AccessItem, AccessRole};

/// Names of the keys that are not digits.
const NAMES: [(&str, &str); 20] = [
    ("back", "pdfEditor31.calc.back"),
    ("MR", "pdfEditor31.calc.memoryRecall"),
    ("MC", "pdfEditor31.calc.memoryClear"),
    ("MS", "pdfEditor31.calc.memoryStore"),
    ("M+", "pdfEditor31.calc.memoryAdd"),
    ("M-", "pdfEditor31.calc.memoryTake"),
    ("*", "pdfEditor31.calc.times"),
    ("+/-", "pdfEditor31.calc.sign"),
    ("-", "pdfEditor31.calc.minus"),
    ("GT", "pdfCalc14.grandTotal"),
    ("/", "pdfEditor31.calc.divide"),
    ("%", "pdfEditor31.calc.percent"),
    ("ST", "pdfCalc14.subtotal"),
    ("C", "pdfEditor31.calc.clear"),
    ("sqrt", "pdfEditor31.calc.root"),
    ("+", "pdfEditor31.calc.plus"),
    ("=", "pdfEditor31.calc.equals"),
    ("CE", "pdfEditor31.calc.clearEntry"),
    ("1/x", "pdfEditor31.calc.reciprocal"),
    (".", "pdfEditor31.calc.point"),
];

impl EditorWindow {
    fn calc_tool31(&self, c: &Calc, id: &str, key: &str) -> String {
        let value = match (id, c.rounding) {
            ("decimals", _) if c.decimals == FLOAT => self.t("pdfCalc14.float"),
            ("decimals", _) => c.decimals.to_string(),
            ("rounding", Rounding::Up) => self.t("pdfCalc14.roundUp"),
            ("rounding", Rounding::Half) => self.t("pdfCalc14.roundHalf"),
            ("rounding", Rounding::Down) => self.t("pdfCalc14.roundDown"),
            _ => String::new(),
        };
        with31(&self.t(key), &value)
    }

    /// The elements of the open calculator.
    pub(crate) fn calc_items31(&self) -> Vec<AccessItem> {
        let Some(c) = &self.calc14 else {
            return Vec::new();
        };
        let k = self.r.ui_scale() / 1.25;
        let [ox, oy] = c.origin(self.r.window_size(), k);
        let at = |r: [f32; 4]| [ox + r[0] * k, oy + r[1] * k, r[2] * k, r[3] * k];
        let button = |id: &str, name: String, r: [f32; 4]| {
            let mut i = item31(format!("calc:{id}"), name, AccessRole::Button, at(r));
            i.enabled = c.can(id);
            i
        };
        let edit = |id: String, name: String, r: [f32; 4]| {
            item31(format!("calc:{id}"), name, AccessRole::Edit, at(r))
        };
        let display = with31(&self.t("pdfEditor31.calc.display"), &c.display());
        let mut out = vec![edit("display".into(), display, [18.0, 126.0, 381.0, 51.0])];
        for (id, r) in keys() {
            let name = NAMES.iter().find(|n| n.0 == id);
            let name = name.map_or_else(|| id.to_owned(), |n| self.t(n.1));
            out.push(button(id, name, r));
        }
        for (id, key, x, _) in TOOLS {
            let r = [x - 36.0, 34.0, 72.0, 76.0];
            out.push(button(id, self.calc_tool31(c, id, key), r));
        }
        let to_pdf = self.t("pdfCalc14.toPdf");
        out.push(button("pdf", to_pdf, [774.0, 45.0, 162.0, 45.0]));
        let name = with31(&self.t("pdfEditor31.calc.tapeName"), &c.name);
        out.push(edit("name".into(), name, [435.0, 126.0, 501.0, 51.0]));
        let rows = c.now.tape.iter().enumerate().skip(c.scroll).take(FIT);
        for (n, (i, l)) in rows.enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = TAPE_TOP + n as f32 * ROW;
            let row = i + 1;
            let name = with31(
                &format!("{} {row}", self.t("pdfCalc14.comment")),
                l.comment.trim(),
            );
            let on = c.selected == Some(i);
            let mut a = edit(format!("comment{i}"), name, [471.0, y, 280.0, ROW]);
            a.selected = on;
            out.push(a);
            let amount = if c.focus == Focus::Amount(i) {
                c.edit.clone()
            } else {
                c.amount(l)
            };
            let name = format!("{} {row}: {amount} {}", self.t("pdfCalc14.amount"), l.op);
            let mut a = edit(format!("amount{i}"), name, [759.0, y, 137.0, ROW]);
            a.selected = on;
            out.push(a);
        }
        out.push(button(
            "close",
            self.t("pdfReader.close"),
            [904.0, 0.0, 50.0, 31.0],
        ));
        let title = self.t("pdfEditor.calculator").replace('\u{a0}', " ");
        let memory = format!("{} = {}", self.t("pdfCalc14.memory"), c.text(c.now.memory));
        let whole = at([0.0, 0.0, SIZE.0, SIZE.1]);
        let title = format!("{title}. {memory}");
        out.push(item31("calc".into(), title, AccessRole::Window, whole));
        out
    }

    /// Element of the calculator with the keyboard.
    pub(crate) fn calc_focus31(&self) -> Option<String> {
        Some(match self.calc14.as_ref()?.focus {
            Focus::Keys => "calc:display".into(),
            Focus::Name => "calc:name".into(),
            Focus::Comment(i) => format!("calc:comment{i}"),
            Focus::Amount(i) => format!("calc:amount{i}"),
        })
    }

    /// Whether the calculator lies over the middle of `r`.
    pub(crate) fn under_calc31(&self, r: [f32; 4]) -> bool {
        let Some(c) = &self.calc14 else { return false };
        let k = self.r.ui_scale() / 1.25;
        let [x, y] = c.origin(self.r.window_size(), k);
        let over = [x, y, SIZE.0 * k, SIZE.1 * k];
        inside(over, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
    }
}
