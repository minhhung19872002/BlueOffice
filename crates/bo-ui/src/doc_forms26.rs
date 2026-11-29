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
            // Entry, Table identifier (its i), Level, Mark as the reference underlines them.
            f.form.set_access("entryL", 0);
            f.form.set_access("tableL", 6);
            f.form.set_access("levelL", 0);
            f.form.set_access("ok", 0);
            f.form.select_all("entry");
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
            f.canvas("assignButton", [33.0, 125.0, 66.0, 52.0]);
            f.label(
                "assignButtonL",
                [113.0, 143.0, 150.0, 18.0],
                &tr("doc26.button", "Button"),
            );
            f.canvas("assignKeyboard", [312.0, 125.0, 66.0, 52.0]);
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
            // Access keys underlined as the reference: Macro name, Button, Keyboard, Store
            // macro in, Description; the name selected whole.
            for id in [
                "nameL",
                "assignButtonL",
                "assignKeyboardL",
                "storeL",
                "descL",
            ] {
                f.form.set_access(id, 0);
            }
            f.form.select_all("name");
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
            // Wrapped over two lines as the reference's text.
            f.form.add(
                "hint",
                None,
                [18.0, 46.0, 396.0, 44.0],
                super::form::Kind::Note(tr(
                    "doc26.placeholderHint",
                    "Type the tag name of the source. You can add more information to this source later by clicking Edit in the Source Manager.",
                )),
            );
            let next = c.extra["r26"]["placeholder"]
                .as_str()
                .unwrap_or("Placeholder1")
                .to_owned();
            f.edit("tag", [18.0, 120.0, 396.0, 26.0], &next);
            f.ok_cancel(s);
            f.form.select_all("tag");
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
            (DocFormKind::RecordMacro26, "assignButton" | "assignKeyboard") => {
                self.r27_record_tile(id)
            }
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
    pub(super) fn r26_record(&self) -> FormOut {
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

impl DocForm {
    /// The focused box's text is selected whole (tests).
    #[cfg(test)]
    pub(crate) fn r26_all_selected(&self) -> bool {
        self.form.all_selected()
    }

    /// Record Macro: Alt+B / Alt+K press the Button / Keyboard tiles (their labels carry the
    /// access keys, as the reference).
    pub(super) fn r26_key(&mut self, k: crate::Key, m: crate::Mods) -> Option<FormOut> {
        if self.kind != DocFormKind::RecordMacro26 || !m.alt || m.ctrl {
            return None;
        }
        match k {
            crate::Key::Letter('b') => Some(self.r27_record_tile("assignButton")),
            crate::Key::Letter('k') => Some(self.r27_record_tile("assignKeyboard")),
            _ => None,
        }
    }

    /// A press on a Record Macro tile.
    pub(super) fn r26_canvas(&mut self, id: &str) -> Option<FormOut> {
        (self.kind == DocFormKind::RecordMacro26 && matches!(id, "assignButton" | "assignKeyboard"))
            .then(|| self.r27_record_tile(id))
    }
}

/// The Record Macro tiles: a light face in a grey frame (the reference's 66 × 52 px tiles)
/// with BlueOffice's own symbols — a toolbar button under a pointer, a keyboard.
pub(super) fn paint_canvas(
    _f: &DocForm,
    id: &str,
    r: [f32; 4],
    p: &mut dyn crate::Painter,
    _font: &crate::Font,
) -> bool {
    use bo_render::{PathSeg as S, Rgba};
    if !matches!(id, "assignButton" | "assignKeyboard") {
        return false;
    }
    let [x, y, w, h] = r;
    let k = h / 52.0;
    p.fill_rect(x, y, w, h, Rgba(0xad, 0xad, 0xad, 255));
    p.fill_rect(
        x + 1.0,
        y + 1.0,
        w - 2.0,
        h - 2.0,
        Rgba(0xfd, 0xfd, 0xfd, 255),
    );
    let ink = Rgba(0x42, 0x42, 0x42, 255);
    let accent = Rgba(0x00, 0x5f, 0xb8, 255);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let line = Some((ink, (1.2 * k).max(1.0)));
    if id == "assignButton" {
        // A toolbar button (rounded square with a blue dot) and a pointer at its corner.
        let (bx, by, s) = (cx - 13.0 * k, cy - 11.0 * k, 20.0 * k);
        p.path(
            &[
                S::M(bx + 3.0 * k, by),
                S::L(bx + s - 3.0 * k, by),
                S::Q(bx + s, by, bx + s, by + 3.0 * k),
                S::L(bx + s, by + s - 3.0 * k),
                S::Q(bx + s, by + s, bx + s - 3.0 * k, by + s),
                S::L(bx + 3.0 * k, by + s),
                S::Q(bx, by + s, bx, by + s - 3.0 * k),
                S::L(bx, by + 3.0 * k),
                S::Q(bx, by, bx + 3.0 * k, by),
                S::Z,
            ],
            None,
            line,
        );
        p.fill_rect(bx + 7.0 * k, by + 7.0 * k, 6.0 * k, 6.0 * k, accent);
        let (px, py) = (bx + 15.0 * k, by + 14.0 * k);
        p.path(
            &[
                S::M(px, py),
                S::L(px, py + 13.0 * k),
                S::L(px + 3.5 * k, py + 9.5 * k),
                S::L(px + 6.5 * k, py + 15.0 * k),
                S::L(px + 8.5 * k, py + 14.0 * k),
                S::L(px + 5.5 * k, py + 8.5 * k),
                S::L(px + 10.0 * k, py + 8.5 * k),
                S::Z,
            ],
            Some(Rgba(255, 255, 255, 255)),
            line,
        );
    } else {
        // A keyboard: a frame with three rows of keys and a space bar.
        let (kx, ky, kw, kh) = (cx - 15.0 * k, cy - 9.0 * k, 30.0 * k, 18.0 * k);
        p.path(
            &[
                S::M(kx, ky),
                S::L(kx + kw, ky),
                S::L(kx + kw, ky + kh),
                S::L(kx, ky + kh),
                S::Z,
            ],
            None,
            line,
        );
        let key = (3.0 * k).round().max(2.0);
        for row in 0..3 {
            let n = if row == 2 { 2 } else { 6 };
            for i in 0..n {
                let kx0 = if row == 2 {
                    kx + (4.0 + 18.0 * i as f32) * k
                } else {
                    kx + (3.0 + 4.5 * i as f32) * k
                };
                let wk = if row == 2 { 4.0 * k } else { key };
                p.fill_rect(
                    kx0.round(),
                    (ky + (3.0 + 4.5 * row as f32) * k).round(),
                    wk,
                    key,
                    ink,
                );
            }
        }
        p.fill_rect(kx + 9.0 * k, ky + 12.0 * k, 12.0 * k, key, accent);
    }
    true
}
