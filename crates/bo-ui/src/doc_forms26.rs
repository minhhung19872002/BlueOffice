//! Dialogs of BlueDoc round 26 (docs/ui/REPORT.md "Vòng 26"), opened by the reference word
//! processor's shortcuts: Mark Table of Contents Entry (Alt+Shift+O; a TC field, ECMA-376
//! Part 1, §17.16.5.69 TC with its `\f` table identifier and `\l` level switches) and Apply
//! Styles (Ctrl+Shift+S; the paragraph style by name, Reapply, Modify…, the Styles pane).
//! Sizes measured on the reference's dialogs at 125 % (442 × 202 and 288 × 206 px with their
//! frames). A child module of `doc_forms`.
use super::{DocForm, DocFormKind, FormContext, FormOut};
use crate::strings::Strings;
use serde_json::json;

fn t(s: &Strings, key: &str, fallback: &str) -> String {
    let v = s.get(key);
    if v == key {
        fallback.to_owned()
    } else {
        v.to_owned()
    }
}

/// Which round-26 dialog `kind` is.
pub(super) fn handles(kind: DocFormKind) -> bool {
    matches!(
        kind,
        DocFormKind::MarkToc26
            | DocFormKind::ApplyStyles26
            | DocFormKind::RecordMacro26
            | DocFormKind::Placeholder26
    )
}

/// The TC field code of a Mark Table of Contents Entry (quotes in the entry doubled away).
pub(crate) fn tc_code(entry: &str, table: char, level: i32) -> String {
    let entry = entry.trim().replace('"', "'");
    // As the reference writes it: TC "gamma" \f C \l "1".
    format!(
        "TC \"{entry}\" \\f {} \\l \"{}\"",
        table.to_ascii_uppercase(),
        level.clamp(1, 9)
    )
}

pub(super) fn open(kind: DocFormKind, s: &Strings, c: &FormContext) -> DocForm {
    let tr = |k: &str, f: &str| t(s, k, f);
    match kind {
        DocFormKind::MarkToc26 => {
            // Reference: 442 × 202 px with its frame; Entry box, Table identifier (A–Z,
            // C chosen), Level 1–9, Mark (default) and Cancel.
            let mut f = DocForm::new(
                kind,
                &tr("doc26.markTocTitle", "Mark Table of Contents Entry"),
                (442.0, 202.0),
                vec![],
            );
            f.label(
                "entryL",
                [18.0, 56.0, 60.0, 18.0],
                &tr("doc26.entry", "Entry:"),
            );
            let entry: String = c.selection.lines().next().unwrap_or("").to_owned();
            f.edit("entry", [64.0, 52.0, 360.0, 24.0], &entry);
            f.label(
                "tableL",
                [18.0, 92.0, 110.0, 18.0],
                &tr("doc26.tableId", "Table identifier:"),
            );
            let ids: Vec<String> = ('A'..='Z').map(|c| c.to_string()).collect();
            f.combo("table", [122.0, 86.0, 92.0, 28.0], ids, 2);
            f.label(
                "levelL",
                [18.0, 124.0, 60.0, 18.0],
                &tr("doc26.level", "Level:"),
            );
            f.spin("level", [122.0, 120.0, 92.0, 26.0], 1, 1, 9);
            f.form
                .ok_cancel(&tr("doc26.mark", "Mark"), &tr("common.cancel", "Cancel"));
            f
        }
        DocFormKind::ApplyStyles26 => {
            // Reference: a 288 × 206 px floating pane — Style Name box with the caret's style,
            // Reapply, Modify…, the Styles pane button, AutoComplete style names.
            let mut f = DocForm::new(
                kind,
                &tr("doc26.applyStyles", "Apply Styles"),
                (288.0, 206.0),
                vec![],
            );
            f.label(
                "nameL",
                [14.0, 50.0, 200.0, 18.0],
                &tr("doc26.styleName", "Style Name:"),
            );
            let paras: Vec<&(String, String, bool)> = c.styles.iter().filter(|s| s.2).collect();
            let names: Vec<String> = paras.iter().map(|s| s.1.clone()).collect();
            let cur = c.extra["r26"]["style"]
                .as_str()
                .unwrap_or("Normal")
                .to_owned();
            let sel = paras
                .iter()
                .position(|s| s.0 == cur || s.1 == cur)
                .unwrap_or(0);
            f.style_ids = paras.iter().map(|s| s.0.clone()).collect();
            f.combo("style", [14.0, 72.0, 260.0, 24.0], names, sel);
            f.button(
                "ok",
                [14.0, 110.0, 76.0, 28.0],
                &tr("doc26.reapply", "Reapply"),
                true,
            );
            f.button(
                "modify",
                [100.0, 110.0, 84.0, 28.0],
                &tr("doc26.modify", "Modify..."),
                false,
            );
            f.button("pane", [196.0, 110.0, 32.0, 28.0], "A", false);
            f.check(
                "auto",
                [14.0, 150.0, 260.0, 20.0],
                &tr("doc26.autoComplete", "AutoComplete style names"),
                true,
            );
            f
        }
        DocFormKind::RecordMacro26 => {
            // Reference: 594 × 383 px — Macro name (Macro1…), Assign macro to Button /
            // Keyboard, Store macro in, Description, OK / Cancel.
            let mut f = DocForm::new(
                kind,
                &tr("doc26.recordTitle", "Record Macro"),
                (594.0, 383.0),
                vec![],
            );
            f.label(
                "nameL",
                [18.0, 48.0, 300.0, 18.0],
                &tr("doc26.macroName", "Macro name:"),
            );
            let name = c.extra["r26"]["next"]
                .as_str()
                .unwrap_or("Macro1")
                .to_owned();
            f.edit("name", [18.0, 68.0, 558.0, 26.0], &name);
            f.group(
                "assignG",
                [18.0, 98.0, 558.0, 18.0],
                &tr("doc26.assignTo", "Assign macro to"),
            );
            // Square tiles (66 × 52 px) with their names to the right, as the reference;
            // the tiles show BlueOffice's own symbols.
            f.button("assignButton", [33.0, 125.0, 66.0, 52.0], "\u{25AD}", false);
            f.label(
                "assignButtonL",
                [113.0, 143.0, 150.0, 18.0],
                &tr("doc26.button", "Button"),
            );
            f.button(
                "assignKeyboard",
                [312.0, 125.0, 66.0, 52.0],
                "\u{2328}",
                false,
            );
            f.label(
                "assignKeyboardL",
                [392.0, 143.0, 150.0, 18.0],
                &tr("doc26.keyboard", "Keyboard"),
            );
            f.label(
                "storeL",
                [18.0, 190.0, 300.0, 18.0],
                &tr("doc26.storeIn", "Store macro in:"),
            );
            f.combo(
                "store",
                [18.0, 210.0, 558.0, 28.0],
                vec![tr("doc26.allDocs", "All Documents (BlueDoc)")],
                0,
            );
            f.label(
                "descL",
                [18.0, 244.0, 300.0, 18.0],
                &tr("doc26.description", "Description:"),
            );
            f.edit("desc", [18.0, 263.0, 558.0, 56.0], "");
            f.ok_cancel(s);
            f
        }
        DocFormKind::Placeholder26 => {
            // Insert Citation › Add New Placeholder…: the tag of a source to fill in later.
            let mut f = DocForm::new(
                kind,
                &tr("doc26.placeholderTitle", "Placeholder Name"),
                (432.0, 205.0),
                vec![],
            );
            f.label(
                "hint",
                [18.0, 46.0, 396.0, 44.0],
                &tr(
                    "doc26.placeholderHint",
                    "Type the tag name of the source. You can add more information to this source later by clicking Edit in the Source Manager.",
                ),
            );
            let next = c.extra["r26"]["placeholder"]
                .as_str()
                .unwrap_or("Placeholder1")
                .to_owned();
            f.edit("tag", [18.0, 120.0, 396.0, 26.0], &next);
            f.ok_cancel(s);
            f
        }
        _ => DocForm::new(kind, "", (300.0, 200.0), vec![]),
    }
}

impl DocForm {
    pub(super) fn r26_clicked(&mut self, id: &str) -> Option<FormOut> {
        // View › Macros: Run / Delete of a macro BlueDoc recorded (VBA is never run).
        if self.kind == DocFormKind::Macros && matches!(id, "run" | "delete") {
            let recorded = self
                .r17_macro_module()
                .is_some_and(|m| m.starts_with('\u{1}'));
            if !recorded {
                return Some(FormOut::Redraw);
            }
            let name = self.text("name");
            let action = if id == "run" {
                "runMacro"
            } else {
                "deleteMacro"
            };
            return Some(FormOut::Run(
                vec![json!({ "cmd": "ui.action", "id": format!("r26.{action}:{name}") })],
                true,
            ));
        }
        if !handles(self.kind) {
            return None;
        }
        Some(match (self.kind, id) {
            (DocFormKind::ApplyStyles26, "modify") => {
                let sid = self
                    .sel("style")
                    .and_then(|i| self.style_ids.get(i))
                    .cloned()
                    .unwrap_or_default();
                FormOut::Run(
                    vec![json!({ "cmd": "ui.action", "id": format!("r26.modifyStyle:{sid}") })],
                    true,
                )
            }
            (DocFormKind::RecordMacro26, "assignButton" | "assignKeyboard") => self.r26_record(),
            (DocFormKind::ApplyStyles26, "pane") => FormOut::Run(
                vec![json!({ "cmd": "ui.action", "id": "view.stylesPane" })],
                true,
            ),
            _ => return None,
        })
    }

    pub(super) fn r26_ok(&mut self) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        Some(match self.kind {
            DocFormKind::MarkToc26 => {
                let entry = self.text("entry");
                if entry.trim().is_empty() {
                    return Some(FormOut::Close);
                }
                let table = char::from(
                    b'A' + u8::try_from(self.sel("table").unwrap_or(2))
                        .unwrap_or(2)
                        .min(25),
                );
                let level = self.text("level").trim().parse().unwrap_or(1);
                FormOut::Run(
                    vec![json!({ "cmd": "insertField", "instr": tc_code(&entry, table, level) })],
                    true,
                )
            }
            DocFormKind::ApplyStyles26 => {
                let id = self
                    .sel("style")
                    .and_then(|i| self.style_ids.get(i))
                    .cloned()
                    .unwrap_or_else(|| "Normal".into());
                FormOut::Run(vec![json!({ "cmd": "applyStyle", "id": id })], true)
            }
            DocFormKind::RecordMacro26 => self.r26_record(),
            DocFormKind::Placeholder26 => {
                // A citation of a source that only has its tag (§22.6.2 b:Tag).
                let tag: String = self
                    .text("tag")
                    .trim()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if tag.is_empty() {
                    return Some(FormOut::Redraw);
                }
                FormOut::Run(
                    vec![json!({
                        "cmd": "citeInsert",
                        "citation": { "items": [{ "tag": tag }] },
                        "sources": [{ "tag": tag, "kind": "Book" }],
                    })],
                    true,
                )
            }
            _ => FormOut::Close,
        })
    }

    /// Record Macro OK (and the Button / Keyboard tiles): start recording under the name.
    fn r26_record(&self) -> FormOut {
        let name: String = self
            .text("name")
            .trim()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if name.is_empty() {
            return FormOut::Redraw;
        }
        let spec = json!({ "name": name, "description": self.text("desc") });
        FormOut::Run(
            vec![json!({ "cmd": "ui.action", "id": format!("r26.startRecording:{spec}") })],
            true,
        )
    }
}
