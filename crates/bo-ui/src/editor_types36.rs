//! Round 36: the settings of the Attachments panel (laid out as the reference's Security
//! Settings, measured at 125 %): for each type of file whether an attachment of it is opened,
//! asked about, or never opened. Programs and scripts are only ever saved, whatever is set.
use crate::editor_dlg8::FormWhat;
use crate::editor_dlg8b::presets_file;
use crate::editor_form8::{button, edit, group, label, Ctl, Form, On, Val};
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::reader_window::panels8::{Opening36, SAFE_TYPES};
use std::collections::BTreeMap;

const ROWS: usize = 7;
const WORDS: [(Opening36, &str); 3] = [
    (Opening36::Ask, "ask"),
    (Opening36::Always, "always"),
    (Opening36::Never, "never"),
];

fn file() -> Option<std::path::PathBuf> {
    presets_file().map(|f| f.with_file_name("editor-attachments.txt"))
}

/// An extension as it is compared: without a dot, small letters.
fn extension(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches(['*', '.']).to_lowercase();
    let good = !s.is_empty() && s.len() <= 16 && s.chars().all(char::is_alphanumeric);
    good.then_some(s)
}

/// Lines `extension<TAB>ask|always|never`. What is not understood is left out, and a program is
/// never one to open.
pub(crate) fn parse_types(text: &str) -> BTreeMap<String, Opening36> {
    let one = |l: &str| {
        let (e, w) = l.split_once('\t')?;
        let how = WORDS.iter().find(|x| x.1 == w.trim())?.0;
        let e = extension(e)?;
        (how == Opening36::Never || SAFE_TYPES.contains(&e.as_str())).then_some((e, how))
    };
    text.lines().filter_map(one).collect()
}

fn types_text(types: &BTreeMap<String, Opening36>) -> String {
    let word = |how: Opening36| WORDS.iter().find(|x| x.0 == how).map_or("ask", |x| x.1);
    let mut out = String::new();
    for (e, how) in types {
        out.push_str(e);
        out.push('\t');
        out.push_str(word(*how));
        out.push('\n');
    }
    out
}

impl EditorWindow {
    /// Read the types once, before an attachment is opened or the dialog shows.
    pub(crate) fn load_types36(&mut self) {
        if self.types_read36 {
            return;
        }
        self.types_read36 = true;
        if let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) {
            *self.r.opening36() = parse_types(&text);
        }
    }

    fn store_types36(&mut self) {
        let text = types_text(self.r.opening36());
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(f, text) {
            self.set_status(&e.to_string());
        }
    }

    pub(crate) fn open_types36(&mut self) {
        self.load_types36();
        let f = self.types_form36(0);
        self.form8.push((f, FormWhat::D36(Dlg36::Types)));
    }

    /// The dialog with row `sel` chosen.
    fn types_form36(&mut self, sel: usize) -> Form {
        let types = self.r.opening36().clone();
        let t = |k: &str| self.t(k);
        let how = |o: Opening36| {
            t(match o {
                Opening36::Ask => "pdfTypes36.ask",
                Opening36::Always => "pdfTypes36.always",
                Opening36::Never => "pdfTypes36.never",
            })
        };
        let sel = sel.min(types.len().saturating_sub(1));
        let first = sel.saturating_sub(ROWS - 1);
        let rows = (types.iter().skip(first).take(ROWS))
            .map(|(e, o)| vec![format!(".{e}"), how(*o)])
            .collect();
        let on = if types.is_empty() {
            On::Never
        } else {
            On::Always
        };
        let mut c = vec![
            label(22.0, 65.0, t("pdfTypes36.extension")),
            edit("ext", [150.0, 51.0, 120.0, 28.0], On::Always),
            button(
                "add",
                [280.0, 50.0, 123.0, 32.0],
                t("pdfTypes36.add"),
                On::Always,
            ),
            button(
                "remove",
                [413.0, 50.0, 123.0, 32.0],
                t("pdfPanels.delete"),
                on,
            ),
            Ctl::Table {
                r: [22.0, 97.0, 641.0, 225.0],
                cols: vec![(t("pdfTypes36.type"), 128.0), (t("pdfTypes36.what"), 513.0)],
                rows,
            },
            group(t("pdfTypes36.settings"), [22.0, 341.0, 641.0, 126.0]),
        ];
        for (k, (o, _)) in WORDS.into_iter().enumerate() {
            c.push(button(
                ["ask", "always", "never"][k],
                [40.0, 358.0 + 35.0 * k as f32, 600.0, 28.0],
                how(o),
                on,
            ));
        }
        c.push(button(
            "cancel",
            [572.0, 480.0, 91.0, 28.0],
            t("pdfIds25.close"),
            On::Always,
        ));
        c.push(label(22.0, 494.0, String::new()));
        let mut f = Form::new(t("pdfTypes36.title"), (682.0, 524.0), c).focused("ext");
        if !types.is_empty() {
            f.set("row", Val::Pick(sel - first));
        }
        f.default = "add";
        f
    }

    /// The chosen extension and its place.
    fn type_chosen36(&mut self) -> Option<(usize, String)> {
        let row = self.form8.last()?.0.pick("row");
        // The rows before the ones shown: the first row's text tells which it is.
        let first = self.form8.last()?.0.ctls.iter().find_map(|c| match c {
            Ctl::Table { rows, .. } => rows.first()?.first().cloned(),
            _ => None,
        })?;
        let types = self.r.opening36();
        let at = types.keys().position(|e| format!(".{e}") == first)? + row;
        Some((at, types.keys().nth(at)?.clone()))
    }

    pub(crate) fn types36_button(&mut self, id: &str) {
        let mut said = None;
        let mut sel = self.type_chosen36().map_or(0, |c| c.0);
        match id {
            "add" => {
                let text = self
                    .form8
                    .last()
                    .map(|f| f.0.text("ext"))
                    .unwrap_or_default();
                let Some(e) = extension(&text) else {
                    return;
                };
                let safe = SAFE_TYPES.contains(&e.as_str());
                if !safe {
                    said = Some("pdfTypes36.onlySaved");
                }
                let how = if safe {
                    Opening36::Ask
                } else {
                    Opening36::Never
                };
                let types = self.r.opening36();
                types.entry(e.clone()).or_insert(how);
                sel = types.keys().position(|k| *k == e).unwrap_or(0);
            }
            "remove" => {
                if let Some((_, e)) = self.type_chosen36() {
                    self.r.opening36().remove(&e);
                }
            }
            "ask" | "always" | "never" => {
                let Some((_, e)) = self.type_chosen36() else {
                    return;
                };
                let how = WORDS
                    .iter()
                    .find(|w| w.1 == id)
                    .map_or(Opening36::Ask, |w| w.0);
                if how != Opening36::Never && !SAFE_TYPES.contains(&e.as_str()) {
                    said = Some("pdfTypes36.onlySaved");
                } else {
                    self.r.opening36().insert(e, how);
                }
            }
            _ => return,
        }
        self.store_types36();
        let mut f = self.types_form36(sel);
        if let (Some(k), Some(Ctl::Label { text, .. })) = (said, f.ctls.last_mut()) {
            *text = self.t(k);
        }
        if let Some(top) = self.form8.last_mut() {
            top.0 = f;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_types, types_text};
    use crate::editor_form8::Val;
    use crate::editor_tests::{window, Fixed, Rec};
    use crate::reader_window::panels8::Opening36;
    use crate::Input;

    #[test]
    fn a_program_is_never_one_to_open() {
        let t = parse_types("txt\talways\nexe\talways\nps1\tnever\n.PNG\task\nbad\nx y\tnever\n");
        let keys: Vec<&str> = t.keys().map(String::as_str).collect();
        assert_eq!(keys, ["png", "ps1", "txt"]);
        assert_eq!(parse_types(&types_text(&t)), t);
    }

    #[test]
    fn types_are_added_changed_and_removed() {
        let mut w = window(1);
        w.run("panel.attachments", &Fixed);
        w.paint(&mut Rec::default());
        let (x, y) = w.r.panel_tool_point36("att36.types").expect("tool");
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        for e in ["txt", "*.EXE"] {
            let f = &mut w.form8.last_mut().expect("dialog").0;
            f.set("ext", Val::Text(e.into()));
            w.form8_button("add");
        }
        // The program is chosen now: it stays one that is not opened.
        w.form8_button("always");
        assert_eq!(w.r.opening36()["exe"], Opening36::Never);
        let f = &mut w.form8.last_mut().expect("dialog").0;
        f.set("row", Val::Pick(1));
        w.form8_button("always");
        assert_eq!(w.r.opening36()["txt"], Opening36::Always);
        w.form8_button("remove");
        assert_eq!(w.r.opening36().len(), 1);
    }
}
