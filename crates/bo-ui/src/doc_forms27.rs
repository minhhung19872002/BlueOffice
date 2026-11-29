//! Dialogs of BlueDoc round 27 (docs/ui/REPORT.md "Vòng 27"): BlueDoc Help (F1) — BlueOffice's
//! own help: a list of topics and the chosen topic's text (no online content, no add-in);
//! AutoFormat (Format › AutoFormat…: AutoFormat now / review each change, the document type
//! and the Options… button to the AutoCorrect AutoFormat page). A child module of `doc_forms`.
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

/// Help topics: (title key, English title, body key, English body; lines split by `\n`).
pub(crate) const TOPICS: [(&str, &str, &str, &str); 7] = [
    (
        "doc27.hStart",
        "Getting started",
        "doc27.hStartBody",
        "BlueDoc writes and edits documents in the .docx format.\nType in the page; the Home tab formats text and paragraphs.\nFile › New starts a document; File › Open opens one.\nThe status bar shows the page, the word count and the zoom.",
    ),
    (
        "doc27.hKeys",
        "Keyboard shortcuts",
        "doc27.hKeysBody",
        "Ctrl+B / I / U: bold, italic, underline.   Ctrl+Z / Y: undo, redo.\nCtrl+C / X / V: copy, cut, paste (also Ctrl+Insert, Shift+Delete, Shift+Insert).\nCtrl+A or Ctrl+Num5: select all.   Ctrl+F: find.   Ctrl+H: replace.\nF6 / Shift+F6: move between the document, panes, status bar and ribbon.\nAlt or F10: key tips for every ribbon command.\nAlt+0233 on the keypad types é (any character by its code).",
    ),
    (
        "doc27.hFormat",
        "Formatting text",
        "doc27.hFormatBody",
        "Choose a style in the Styles gallery to format a paragraph.\nCtrl+E / L / R / J centre, left-align, right-align or justify;\nCtrl+Shift+J distributes the characters across the line.\nFormat › AutoFormat applies the AutoCorrect rules to the whole document.",
    ),
    (
        "doc27.hShapes",
        "Shapes and pictures",
        "doc27.hShapesBody",
        "Insert › Shapes draws a shape; Insert › Pictures adds a picture.\nRight-click › Format Shape / Format Picture opens the Format pane:\nfill, line (colour, width, dash, compound, cap, join, arrows,\ngradient line), effects, picture colour and colour tone.",
    ),
    (
        "doc27.hMacros",
        "Recorded macros",
        "doc27.hMacrosBody",
        "View › Macros › Record Macro… records typing and commands.\nAssign it to a button (Quick Access Toolbar) or to a key before recording.\nVBA macros in documents are shown but never run.",
    ),
    (
        "doc27.hFiles",
        "Files and formats",
        "doc27.hFilesBody",
        "BlueDoc opens .docx, .docm, .dotx, .doc, .odt, .rtf, .html and .txt files.\nFile › Save As writes .docx, .pdf and the other formats.\nBlueDoc is compatible with the Microsoft Word (.docx) format.",
    ),
    (
        "doc27.hAbout",
        "About BlueDoc",
        "doc27.hAboutBody",
        "BlueDoc – Soạn thảo văn bản, part of BlueOffice by Bluestar.\nThe interface is drawn by BlueOffice itself (no web view).",
    ),
];

/// Which round-27 dialog `kind` is.
pub(super) fn handles(kind: DocFormKind) -> bool {
    matches!(kind, DocFormKind::Help27 | DocFormKind::AutoFormat27)
}

#[allow(clippy::single_match_else)]
pub(super) fn open(kind: DocFormKind, s: &Strings, _c: &FormContext) -> DocForm {
    let tr = |k: &str, f: &str| t(s, k, f);
    match kind {
        DocFormKind::AutoFormat27 => {
            // The reference: AutoFormat now / AutoFormat and review each change, the
            // document type, Options…, OK and Cancel.
            let mut f = DocForm::new(
                kind,
                &tr("doc27.afTitle", "AutoFormat"),
                (434.0, 296.0),
                vec![],
            );
            f.label(
                "afIntro",
                [18.0, 48.0, 400.0, 18.0],
                &tr(
                    "doc27.afIntro",
                    "BlueDoc will automatically format the whole document.",
                ),
            );
            f.label(
                "afHow",
                [18.0, 80.0, 400.0, 18.0],
                &tr("doc27.afHow", "Please select a type of document:"),
            );
            f.radio(
                "now",
                "afMode",
                [40.0, 110.0, 360.0, 20.0],
                &tr("doc27.afNow", "AutoFormat now"),
                true,
            );
            f.radio(
                "review",
                "afMode",
                [40.0, 136.0, 360.0, 20.0],
                &tr("doc27.afReview", "AutoFormat and review each change"),
                false,
            );
            f.combo(
                "afType",
                [40.0, 174.0, 240.0, 26.0],
                vec![
                    tr("doc27.afGeneral", "General document"),
                    tr("doc27.afLetter", "Letter"),
                    tr("doc27.afEmail", "Email"),
                ],
                0,
            );
            f.button(
                "afOptions",
                [18.0, 248.0, 100.0, 28.0],
                &tr("doc27.afOptions", "Options..."),
                false,
            );
            f.form
                .ok_cancel(&tr("common.ok", "OK"), &tr("common.cancel", "Cancel"));
            f
        }
        _ => {
            let mut f = DocForm::new(
                kind,
                &tr("doc27.helpTitle", "BlueDoc Help"),
                (640.0, 420.0),
                vec![],
            );
            f.label(
                "topicsL",
                [18.0, 48.0, 180.0, 18.0],
                &tr("doc27.helpTopics", "Topics:"),
            );
            let items: Vec<String> = TOPICS.iter().map(|(k, en, ..)| tr(k, en)).collect();
            f.list("topics", [18.0, 72.0, 180.0, 290.0], items, Some(0));
            f.canvas("helpText", [214.0, 72.0, 408.0, 290.0]);
            f.button(
                "close",
                [522.0, 376.0, 100.0, 28.0],
                &tr("common.close", "Close"),
                true,
            );
            // Body texts in the interface language, kept for the canvas.
            f.preview = TOPICS.iter().map(|(_, _, bk, body)| tr(bk, body)).collect();
            f
        }
    }
}

impl DocForm {
    /// Buttons of the round-27 dialogs.
    pub(super) fn r27_clicked(&mut self, id: &str) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        Some(match id {
            "close" => FormOut::Close,
            "afOptions" => FormOut::Run(
                vec![json!({ "cmd": "ui.action", "id": "r27.autoFormatOptions" })],
                true,
            ),
            _ => FormOut::Redraw,
        })
    }

    /// OK of the round-27 dialogs.
    pub(super) fn r27_ok(&mut self) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        Some(match self.kind {
            DocFormKind::AutoFormat27 => {
                let review = self.chosen("afMode") == Some("review");
                FormOut::Run(
                    vec![
                        json!({ "cmd": "ui.action", "id": if review { "r27.autoFormatReview" } else { "r27.autoFormatNow" } }),
                    ],
                    true,
                )
            }
            _ => FormOut::Close,
        })
    }
}

impl DocForm {
    /// Record Macro › Button / Keyboard (round 27): the macro gets a Quick Access Toolbar
    /// button, or the Customize Keyboard dialog opens for it; recording starts then.
    pub(super) fn r27_record_tile(&self, tile: &str) -> FormOut {
        let to = if tile == "assignKeyboard" {
            "r27.recordKeyboard:"
        } else {
            "r27.recordButton:"
        };
        match self.r26_record() {
            // Not closed by the window afterwards: the action replaces this dialog (by
            // Customize Keyboard) or closes it.
            FormOut::Run(cmds, _) => FormOut::Run(
                cmds.into_iter()
                    .map(|mut c| {
                        if let Some(id) = c["id"].as_str() {
                            let id = id.replacen("r26.startRecording:", to, 1);
                            c["id"] = json!(id);
                        }
                        c
                    })
                    .collect(),
                false,
            ),
            other => other,
        }
    }
}

/// The chosen topic's text in the Help dialog.
pub(super) fn paint_canvas(
    f: &DocForm,
    id: &str,
    r: [f32; 4],
    p: &mut dyn crate::Painter,
    font: &crate::Font,
) -> bool {
    use bo_render::Rgba;
    if id != "helpText" {
        return false;
    }
    let [x, y, w, h] = r;
    p.fill_rect(x, y, w, h, Rgba(0xab, 0xab, 0xab, 255));
    p.fill_rect(
        x + 1.0,
        y + 1.0,
        w - 2.0,
        h - 2.0,
        Rgba(0xff, 0xff, 0xff, 255),
    );
    let i = f.sel("topics").unwrap_or(0);
    let Some(body) = f.preview.get(i) else {
        return true;
    };
    let title = match f.form.get("topics").map(|c| &c.kind) {
        Some(super::Kind::List { items, .. }) => items.get(i).cloned().unwrap_or_default(),
        _ => String::new(),
    };
    let k = font.size / 13.5;
    let ink = Rgba(0x26, 0x26, 0x26, 255);
    let bold = crate::Font {
        weight: 700,
        size: (font.size * 1.15).round(),
        ..*font
    };
    p.text_font(&title, x + 10.0 * k, y + 8.0 * k, &bold, ink);
    let line = (font.size * 1.45).round();
    let mut ty = y + 8.0 * k + bold.size * 1.6;
    // Long lines wrap at the box width by a character estimate (the dialog has no measurer
    // here); the topics are written short.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let per = ((w - 20.0 * k) / (font.size * 0.5)).max(10.0) as usize;
    for para in body.split('\n') {
        let mut cur = String::new();
        for word in para.split(' ') {
            if !cur.is_empty() && cur.chars().count() + word.chars().count() + 1 > per {
                p.text_font(&cur, x + 10.0 * k, ty, font, ink);
                ty += line;
                cur.clear();
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        p.text_font(&cur, x + 10.0 * k, ty, font, ink);
        ty += line;
        if ty > y + h - line {
            break;
        }
    }
    true
}
