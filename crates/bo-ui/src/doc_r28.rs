//! BlueDoc round 28 (docs/ui/REPORT.md "Vòng 28"): leftovers of round 27 (F6 onto the active
//! ribbon tab, Line galleries as picture menus, a picture's compound / cap / join) and the
//! context-menu sweep against the reference word processor: the rows the reference shows for a
//! field, hyperlink, comment, list paragraph, tracked change, equation, table cell, misspelt
//! word, header, picture, shape and text box (read with UI Automation on its own menus), and
//! what the new rows do (Copy as Markdown, Copy Link to Location…, Edit / Reply To / Resolve
//! Comment, Add to AutoCorrect ▸, Save as Picture…, Bring to Front ▸ / Send to Back ▸,
//! Change Picture ▸, Add / Edit Text).
use super::{Choice, DocWindow, Menu, MenuItem, Request};
use bo_engine::edit::Command;
use bo_model::RunContent;

#[cfg(test)]
#[path = "doc_r28_tests.rs"]
mod tests;

/// A misspelt word (paragraph, byte range), the word and its corrections.
type AutoCorrectPick = ((usize, usize, usize), String, Vec<String>);

/// Round-28 state of the window.
#[derive(Default)]
pub(super) struct R28 {
    /// Add to AutoCorrect ▸: the misspelt word (paragraph, byte range) and its corrections.
    autocorrect: Option<AutoCorrectPick>,
    /// Copy Link to Location…: bookmarks made so far.
    links: u32,
}

impl DocWindow {
    /// A label (`doc28.*` and others), the English text when the key is missing.
    pub(super) fn r28_t(&self, key: &str, en: &str) -> String {
        let v = self.strings.get(key);
        if v == key {
            en.to_owned()
        } else {
            v.to_owned()
        }
    }

    /// List rows of the context menu: (label, id, unavailable). A numbered paragraph has
    /// round 23's rows; a bulleted one Adjust List Indents…, Separate List and Join To
    /// Previous List (unavailable unless the list continues another one), as the reference.
    pub(super) fn r28_list_rows(&self) -> Vec<(String, String, bool)> {
        let rows = self.r23_ctx_rows(1);
        if rows.is_empty() {
            return Vec::new();
        }
        if self.view.format().numbering {
            return rows.into_iter().map(|(l, id)| (l, id, false)).collect();
        }
        let mut out: Vec<(String, String, bool)> = rows
            .into_iter()
            .take(1)
            .map(|(l, id)| (l, id, false))
            .collect();
        out.push((
            self.r28_t("doc28.separateList", "&Separate List"),
            "ctx.none".into(),
            true,
        ));
        out.push((
            self.r28_t("doc28.joinList", "&Join To Previous List"),
            "ctx.none".into(),
            true,
        ));
        out
    }

    /// Tracked-change rows: Accept / Reject named by the change under the caret
    /// (Insertion, Deletion, Formatting Change), as the reference.
    pub(super) fn r28_change_rows(&self) -> Vec<(String, String)> {
        use bo_edit::revisions::RevKind;
        let Some(s) = self.view.engine().session() else {
            return Vec::new();
        };
        let ids = s.revisions_at_selection();
        let Some(first) = ids.first() else {
            return Vec::new();
        };
        let kind = s
            .revisions()
            .into_iter()
            .find(|r| r.id == *first)
            .map(|r| r.kind);
        let (a, r) = match kind {
            Some(RevKind::Delete | RevKind::MoveFrom) => (
                ("doc28.acceptDeletion", "&Accept Deletion"),
                ("doc28.rejectDeletion", "&Reject Deletion"),
            ),
            Some(RevKind::Format | RevKind::ParagraphFormat) => (
                ("doc28.acceptFormat", "&Accept Formatting Change"),
                ("doc28.rejectFormat", "&Reject Formatting Change"),
            ),
            _ => (
                ("doc28.acceptInsertion", "&Accept Insertion"),
                ("doc28.rejectInsertion", "&Reject Insertion"),
            ),
        };
        vec![
            (self.r28_t(a.0, a.1), "review.accept".into()),
            (self.r28_t(r.0, r.1), "review.reject".into()),
        ]
    }

    /// The selected shape holds text (a text box): Edit Text, else Add Text.
    pub(super) fn r28_shape_has_text(&self) -> bool {
        if self.view.story().is_some() {
            return true;
        }
        self.view
            .engine()
            .session()
            .and_then(bo_edit::Session::tools_shape)
            .and_then(|i| i.shape)
            .is_some_and(|sh| sh.text.is_some())
    }

    /// The misspelt word of the open context menu (spelling, not grammar).
    pub(super) fn r28_spell_word(&self) -> Option<&bo_engine::spell::SpellInfo> {
        self.spell_menu
            .as_ref()
            .filter(|i| i.rule.is_none() && !i.suggestions.is_empty())
    }

    /// Round-28 commands; `None` when `id` is not one.
    pub(super) fn r28_action(&mut self, id: &str) -> Option<bool> {
        Some(match id {
            "r28.copyMarkdown" => {
                self.menu = None;
                let md = self.r28_markdown();
                if md.is_empty() {
                    return Some(false);
                }
                self.requests.push(Request::SetClipboard {
                    text: md,
                    html: String::new(),
                    internal: String::new(),
                });
                true
            }
            // Layout › Columns › More Columns…: the Columns dialog.
            "r28.columns" => {
                self.menu = None;
                self.r3_open_form(crate::doc_forms::DocFormKind::Columns28)
            }
            "r28.copyLinkLocation" => {
                self.menu = None;
                self.r28_copy_link()
            }
            "r28.editComment" | "r28.replyComment" | "r28.resolveComment" => {
                self.menu = None;
                let Some(cid) = self.view.comment_at_caret() else {
                    return Some(false);
                };
                if self.comments_pane.is_none() {
                    self.toggle_comments();
                }
                let a = match id {
                    "r28.replyComment" => crate::doc_comments::CommentAction::Reply(cid),
                    "r28.resolveComment" => crate::doc_comments::CommentAction::Resolve(cid, true),
                    _ => crate::doc_comments::CommentAction::Select(cid),
                };
                self.comments_action(a)
            }
            "r28.shapeText" => {
                self.menu = None;
                // Add Text gives a plain shape a text body first.
                if !self.r28_shape_has_text() {
                    self.r3_run(vec![serde_json::json!({ "cmd": "shapeAddText" })]);
                }
                let Some(sel) = self
                    .view
                    .engine()
                    .session()
                    .map(|s| s.selection().ordered())
                else {
                    return Some(false);
                };
                self.view.run_command(Command::EditTextBox {
                    para: sel.0.para,
                    at: sel.0.offset,
                })
            }
            "r28.saveAsPicture" => {
                self.menu = None;
                self.r28_save_picture()
            }
            "r28.sub.front" | "r28.sub.back" | "r28.sub.change" | "r28.sub.autocorrect" => {
                self.r28_submenu(id)
            }
            _ if id.starts_with("r28.ac:") => {
                self.menu = None;
                let i: usize = id["r28.ac:".len()..].parse().ok()?;
                self.r28_add_autocorrect(i)
            }
            _ => return None,
        })
    }

    /// The selection as Markdown: headings as `#`, list paragraphs as `-` / `1.`, bold and
    /// italic runs as `**` / `*` (the reference's Copy as Markdown).
    fn r28_markdown(&self) -> String {
        let Some(s) = self.view.engine().session() else {
            return String::new();
        };
        let (a, b) = s.selection().ordered();
        if a == b {
            return String::new();
        }
        let mut out = Vec::new();
        for para in a.para..=b.para {
            let Some(p) = bo_model::index::para_by_id(s.doc(), para) else {
                continue;
            };
            let from = if para == a.para { a.offset } else { 0 };
            let to = if para == b.para { b.offset } else { usize::MAX };
            let mut text = String::new();
            let mut at = 0usize;
            for r in &p.runs {
                let mut piece = String::new();
                for c in &r.content {
                    if let RunContent::Text(t) = c {
                        for ch in t.chars() {
                            if at >= from && at < to {
                                piece.push(ch);
                            }
                            at += ch.len_utf8();
                        }
                    } else {
                        at += 1;
                    }
                }
                if piece.trim().is_empty() {
                    text.push_str(&piece);
                    continue;
                }
                let mark = match (r.props.bold == Some(true), r.props.italic == Some(true)) {
                    (true, true) => "***",
                    (true, false) => "**",
                    (false, true) => "*",
                    _ => "",
                };
                text.push_str(mark);
                text.push_str(&piece);
                text.push_str(mark);
            }
            let style = p.props.style.as_deref().unwrap_or("");
            let level = style
                .strip_prefix("Heading")
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| (1..=6).contains(n));
            let line = if let Some(n) = level {
                format!("{} {text}", "#".repeat(n))
            } else if let Some(num) = &p.props.num {
                let indent = "  ".repeat(usize::from(num.ilvl));
                let numbered = self
                    .view
                    .engine()
                    .list_labels()
                    .get(&para)
                    .is_some_and(|l| {
                        l.0.chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphanumeric())
                    });
                if numbered {
                    format!("{indent}1. {text}")
                } else {
                    format!("{indent}- {text}")
                }
            } else {
                text
            };
            out.push(line);
        }
        out.join("\n\n")
    }

    /// Copy Link to Location…: a hidden bookmark (`_Loc…`, §17.13.6.2 bookmarkStart) at the
    /// caret's paragraph and a link to it on the clipboard — the file's address with the
    /// bookmark as its fragment.
    fn r28_copy_link(&mut self) -> bool {
        let Some(s) = self.view.engine().session() else {
            return false;
        };
        let para = s.selection().focus.para;
        let len = s.para_text(para).map_or(0, |t| t.len());
        self.r28.links += 1;
        let name = format!("_Loc{}", self.r28.links);
        let before = self
            .view
            .engine()
            .session()
            .map(bo_edit::Session::selection);
        self.view.run_command(Command::SetSelection {
            selection: bo_edit::Selection {
                anchor: bo_edit::Pos::new(para, 0),
                focus: bo_edit::Pos::new(para, len),
            },
        });
        let ok = self.r3_run(vec![
            serde_json::json!({ "cmd": "bookmarkAdd", "name": name, "hidden": true }),
        ]);
        if let Some(sel) = before {
            self.view
                .run_command(Command::SetSelection { selection: sel });
        }
        let file = self.name.clone();
        let url = format!("{}#{name}", file.replace('\\', "/"));
        self.requests.push(Request::SetClipboard {
            text: url,
            html: String::new(),
            internal: String::new(),
        });
        ok
    }

    /// Save as Picture…: the selected picture's media to a file the user picks.
    fn r28_save_picture(&mut self) -> bool {
        let Some(s) = self.view.engine().session() else {
            return false;
        };
        let Some(img) = s.tools_picture() else {
            return false;
        };
        let Some(bytes) = s.doc().media.get(&img.media) else {
            return false;
        };
        let name = img
            .media
            .rsplit('/')
            .next()
            .unwrap_or("Picture.png")
            .to_owned();
        self.requests.push(Request::SaveBytes {
            name,
            filter: "picture".into(),
            data: bytes.as_ref().clone(),
        });
        true
    }

    /// The sub-menus of round 28's rows, beside the context menu.
    fn r28_submenu(&mut self, id: &str) -> bool {
        let rows: Vec<(String, String)> = match id {
            "r28.sub.front" => crate::doc_r3_menus::menu("picture.bringForward")
                .iter()
                .map(|e| (self.strings.get(e.label).to_owned(), e.id.to_owned()))
                .collect(),
            "r28.sub.back" => crate::doc_r3_menus::menu("picture.sendBackward")
                .iter()
                .map(|e| (self.strings.get(e.label).to_owned(), e.id.to_owned()))
                .collect(),
            "r28.sub.change" => vec![(
                self.r28_t("doc28.fromFile", "From a &File..."),
                "picture.change.file".into(),
            )],
            _ => {
                let Some(info) = self.r28_spell_word().cloned() else {
                    return false;
                };
                let mut v: Vec<(String, String)> = info
                    .suggestions
                    .iter()
                    .take(5)
                    .enumerate()
                    .map(|(i, s)| (s.clone(), format!("r28.ac:{i}")))
                    .collect();
                v.push((
                    self.r28_t("doc28.autoCorrectOptions", "&AutoCorrect Options..."),
                    "tools.autoCorrect".into(),
                ));
                self.r28.autocorrect = Some((
                    (info.para, info.start, info.end),
                    info.word.clone(),
                    info.suggestions.clone(),
                ));
                v
            }
        };
        if rows.is_empty() {
            return false;
        }
        let anchor =
            self.menu
                .as_ref()
                .map_or([self.r10.pointer.0, self.r10.pointer.1, 1.0, 0.0], |m| {
                    let r = m.rect();
                    [r[0] + r[2] - 2.0, self.r10.pointer.1 - 12.0, 1.0, 0.0]
                });
        let items = rows
            .into_iter()
            .map(|(label, id)| MenuItem {
                label: label.replace('&', ""),
                choice: Choice::Command(id),
                checked: false,
                dim: false,
            })
            .collect();
        self.menu = Some(Menu::open(items, anchor, self.size, self.scale));
        true
    }

    /// Add to AutoCorrect ▸ correction `i`: the word is replaced and the pair added to the
    /// AutoCorrect list (so it is corrected as you type from now on).
    fn r28_add_autocorrect(&mut self, i: usize) -> bool {
        let Some(((para, a, b), word, sugg)) = self.r28.autocorrect.take() else {
            return false;
        };
        let Some(to) = sugg.get(i).cloned() else {
            return false;
        };
        let mut opts = self
            .view
            .engine()
            .autocorrect_options()
            .cloned()
            .unwrap_or_default();
        opts.entries.retain(|r| r.from != word);
        opts.entries.push(bo_edit::autocorrect::Replacement {
            from: word,
            to: to.clone(),
        });
        self.view.exec(Command::AutoCorrect {
            options: Some(Box::new(opts)),
            reset: false,
        });
        self.view.replace_range(para, a, b, &to)
    }
}
