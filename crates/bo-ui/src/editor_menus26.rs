//! BlueEditor round 26: menus with the rows, order and icons of the reference editor
//! (black-box, 125 %) that BlueEditor lacked or had as plain lists — Home › Select and
//! Clipboard, Comment › Drawing and Export, Convert › Form, Form › Form to Sheet, Share ›
//! Email — and Organize › Insert from a folder, from a web page and into another file. The
//! menus both PDF apps have (Zoom, Page Fit, Rotate, Split, Read, View Setting, Manage
//! Comments) come from the reader window (`reader_menus24_win.rs`).
use crate::editor_ask29::Put29;
use crate::editor_dlg8::FormWhat;
use crate::editor_fields12::Dlg12;
use crate::editor_form8::{button, combo, edit, label, radio, spin, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::reader_window::panels26::THUMB26;
use crate::reader_window::{ReaderRequest, Tool};
use bo_pdfread::PdfDocument;

/// State of this module.
#[derive(Debug, Default)]
pub(crate) struct Menus26 {
    /// Where the next file of the picked folder goes (none yet: at the insertion point).
    insert_next: Option<usize>,
    /// The web page being fetched is inserted instead of opened.
    pub(crate) web_insert: bool,
    /// The file Insert Into File puts pages in: name and bytes.
    into: Option<(String, Vec<u8>)>,
    /// The page of the thumbnail menu, until the next command.
    pub(crate) page: Option<usize>,
}

impl EditorWindow {
    /// A page command of the thumbnail menu (`thumb26.…`) is for the page that menu was opened
    /// on: remember the page until the next command and return the command itself.
    pub(crate) fn thumb_command26<'a>(&mut self, cmd: &'a str) -> &'a str {
        let Some(c) = cmd.strip_prefix(THUMB26) else {
            // The menu of open files follows Insert Pages.
            if !cmd.starts_with("org9.insertTab.") {
                self.m26.page = None;
            }
            return cmd;
        };
        self.m26.page = self.r.thumb_page26();
        if let Some(p) = self.m26.page {
            self.org.select_range(p, p);
            let several = self.r.thumbs_chosen31();
            if several.contains(&p) {
                self.org.selected = several.into_iter().collect();
            }
        }
        c
    }

    /// Commands of this module; false when `cmd` is not one.
    pub(crate) fn menus26_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "ed.selectMenu" => {
                self.edit.reset(self.r.view_mut());
                self.set_tool(None);
                self.comment.tool = None;
                self.design.tool = None;
                self.tools.tool = None;
                self.r.set_tool(Tool::Select);
                // A click on the icon takes the tool, one on the name below opens the menu
                // (reference, round 31).
                let (x, y) = self.pointer();
                let icon = self.r.control_rect("ed.selectMenu").is_some_and(|b| {
                    crate::editor_window::inside([b[0], b[1], b[2], b[3] / 2.0], x, y)
                });
                if icon {
                    return true;
                }
                self.menu10(
                    &[
                        (
                            "ed.selTextImage",
                            "pdfEditor.selTextImage",
                            Some("selectText"),
                            false,
                        ),
                        (
                            "ed.selAnnot",
                            "pdfEditor.selAnnot",
                            Some("selectAnnot"),
                            false,
                        ),
                    ],
                    Vec::new(),
                    "ed.selectMenu",
                );
            }
            "ed.clipboard" => {
                let text = self.r.view().is_some_and(|v| v.selection().is_some());
                let typing = self
                    .edit
                    .typing
                    .as_ref()
                    .is_some_and(|t| t.selected_text().is_some());
                let one = self.m17.sel.len() == 1;
                self.menu10(
                    &[
                        ("clip26.cut", "pdfHome.cut", Some("cut"), !typing && !one),
                        (
                            "clip26.copy",
                            "pdfReader.copy",
                            Some("copy"),
                            !typing && !one && !text,
                        ),
                        (
                            "clip26.paste",
                            "pdfHome.paste",
                            Some("paste"),
                            !self.r.showing_doc(),
                        ),
                        (
                            "ed.selectAll",
                            "pdfHome.selectAll",
                            Some("selectAll"),
                            !self.r.showing_doc(),
                        ),
                    ],
                    Vec::new(),
                    "ed.clipboard",
                );
            }
            "clip26.cut" | "clip26.copy" | "clip26.paste" => self.clip26(cmd),
            "cm.drawing" => self.menu10(
                &[
                    ("cm.rect", "pdfReader.rectangle", Some("rectangle"), false),
                    ("cm.ellipse", "pdfEditor.ellipse", Some("ellipse"), false),
                    ("cm.polygon", "pdfEditor.polygon", Some("polygon"), false),
                    ("cm.cloud", "pdfEditor.cloud", Some("cloud"), false),
                    ("cm.arrow", "pdfEditor.arrow", Some("arrow"), false),
                    ("cm.line", "pdfEditor.line", Some("line"), false),
                    ("draw.polyline", "pdfDraw.polyline", Some("polyline"), false),
                ],
                Vec::new(),
                "cm.drawing",
            ),
            "cm.exportMenu" => {
                // The comment picked on the page is the one the reader window's list exports.
                if let [a] = &self.m17.sel[..] {
                    self.r.extra.selected = Some(a.clone());
                }
                let none = self.r.extra.selected.is_none();
                self.menu10(
                    &[
                        (
                            "cm.exportXfdf",
                            "pdfEditor26.exportAll",
                            Some("export"),
                            false,
                        ),
                        (
                            "comment.exportSelected24",
                            "pdfEditor26.exportSelected",
                            Some("export"),
                            none,
                        ),
                        (
                            "cm.exportHighlights",
                            "pdfEditor26.exportHighlighted",
                            Some("highlight"),
                            false,
                        ),
                    ],
                    Vec::new(),
                    "cm.exportMenu",
                );
            }
            "conv.form" => self.menu10(
                &[
                    (
                        "conv.form.file",
                        "pdfEditor18.formFile",
                        Some("open"),
                        false,
                    ),
                    (
                        "conv.form.blank",
                        "pdfEditor18.formBlank",
                        Some("file"),
                        false,
                    ),
                ],
                Vec::new(),
                "conv.form",
            ),
            "form.toSheetMenu" => {
                let none = self
                    .r
                    .view()
                    .is_none_or(|v| v.doc().form_fields().is_empty());
                self.menu10(
                    &[
                        (
                            "form.sheetCsv",
                            "pdfEditor.sheetCsv",
                            Some("formToSheet"),
                            none,
                        ),
                        (
                            "form.sheetXlsx",
                            "pdfEditor.sheetXlsx",
                            Some("formToSheet"),
                            none,
                        ),
                        (
                            "form.append24",
                            "pdfReader24.appendSheet",
                            Some("import"),
                            none,
                        ),
                        (
                            "form.combine24",
                            "pdfForm12.combine",
                            Some("combine"),
                            false,
                        ),
                    ],
                    Vec::new(),
                    "form.toSheetMenu",
                );
            }
            "share.mailMenu" => {
                let one = self.r.tab_count26() < 2;
                self.menu10(
                    &[
                        (
                            "share.mail",
                            "pdfEditor11.emailCurrent",
                            Some("mail"),
                            false,
                        ),
                        ("share.mailAll24", "pdfEditor11.emailAll", Some("mail"), one),
                    ],
                    Vec::new(),
                    "share.mailMenu",
                );
            }
            "org9.insertFolder" => {
                self.m26.insert_next = None;
                self.push(ReaderRequest::PickFile {
                    purpose: "insert26.folder".into(),
                    filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
                });
            }
            "org9.insertWeb" => {
                self.open_web18("");
                self.m26.web_insert = true;
                self.folio29.web = false;
            }
            "org9.intoFile" => self.push(ReaderRequest::PickFile {
                purpose: "into26".into(),
                filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
            }),
            _ => return false,
        }
        true
    }

    /// Cut, Copy and Paste: the text being typed, else the selected comment, else the
    /// selected text of the page.
    fn clip26(&mut self, cmd: &str) {
        let m = &crate::editor_window::Estimate;
        if self.edit.typing.is_some() {
            let key = match cmd {
                "clip26.cut" => 'x',
                "clip26.copy" => 'c',
                _ => 'v',
            };
            let ctrl = crate::Mods {
                ctrl: true,
                ..crate::Mods::default()
            };
            self.handle(crate::Input::Key(crate::Key::Letter(key), ctrl), m);
            return;
        }
        let one = match &self.m17.sel[..] {
            [a] => Some(a.clone()),
            _ => None,
        };
        match (cmd, one) {
            ("clip26.paste", _) => self.r.run_command("ctx.paste", m),
            (_, Some(a)) => {
                self.r.extra.selected = Some(a);
                let cut = cmd == "clip26.cut";
                self.r
                    .run_command(if cut { "ctx.cut" } else { "ctx.copyComment" }, m);
                if cut {
                    self.m17.sel.clear();
                }
            }
            ("clip26.copy", None) => self.r.run_command("edit.copy", m),
            _ => {}
        }
    }

    /// Files picked for this module; true when one was ours.
    pub(crate) fn file_picked26(&mut self, purpose: &str, name: &str, bytes: &[u8]) -> bool {
        match purpose {
            // A folder's files come one by one, in the order of their names.
            "insert26" => {
                let at = self.m26.insert_next.unwrap_or_else(|| self.insert_at());
                if let Some(n) = self.insert26(at, name, bytes) {
                    self.m26.insert_next = Some(at + n);
                }
            }
            "into26" => match PdfDocument::open(bytes.to_vec(), bo_pdfread::standard_fonts()) {
                Ok(d) if !PdfDocument::needs_password(bytes) => {
                    let pages = d.page_count();
                    self.m26.into = Some((name.to_owned(), bytes.to_vec()));
                    self.open_into26(name, pages);
                }
                Ok(_) => self.locked26(name),
                Err(e) => self.set_status(&format!("{name}: {e}")),
            },
            _ => return false,
        }
        true
    }

    fn locked26(&mut self, name: &str) {
        let text = format!("{name}: {}", self.t("pdfEditor.passwordProtected"));
        self.set_status(&text);
    }

    /// Insert a whole PDF before page `at`; the number of pages it had.
    pub(crate) fn insert26(&mut self, at: usize, name: &str, bytes: &[u8]) -> Option<usize> {
        if PdfDocument::needs_password(bytes) {
            self.locked26(name);
            return None;
        }
        // Files of a folder that come while one is asked about go after it.
        let at = self.ask_put29.ready().then_some(at);
        let name = name.to_owned();
        self.put29(Put29::Insert { at, name }, bytes.to_vec())
    }

    /// Insert Into File: which pages, and where in the picked file.
    fn open_into26(&mut self, name: &str, pages: usize) {
        let t = |k: &str| self.t(k);
        let n = self.page_total();
        #[allow(clippy::cast_precision_loss)]
        let last = pages.max(1) as f32;
        let shown: String = name.chars().take(48).collect();
        let c: Vec<Ctl> = vec![
            label(24.0, 62.0, format!("{} {shown}", t("pdfEditor26.target"))),
            radio("range", 0, 24.0, 98.0, t("pdfEditor8.allPages")),
            radio("range", 1, 24.0, 132.0, t("pdfEditor8.pagesColon")),
            edit("pages", [130.0, 117.0, 185.0, 30.0], On::If("range", 1)),
            label(330.0, 132.0, format!("{} {n}", t("pdfEditor8.of"))),
            label(24.0, 176.0, t("pdfEditor26.where")),
            combo(
                "where",
                [130.0, 162.0, 185.0, 28.0],
                vec![
                    t("pdfEditor26.atEnd"),
                    t("pdfEditor26.atStart"),
                    t("pdfEditor26.afterPage"),
                ],
                On::Always,
            ),
            spin(
                "after",
                [330.0, 162.0, 92.0, 28.0],
                1.0,
                (1.0, last),
                On::If("where", 2),
            ),
            label(430.0, 176.0, format!("{} {pages}", t("pdfEditor8.of"))),
            label(24.0, 216.0, t("pdfEditor26.asNew")),
            button(
                "ok",
                [294.0, 244.0, 98.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [402.0, 244.0, 98.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor9.intoFile"), (518.0, 290.0), c)
            .with("range", Val::Pick(0))
            .with("where", Val::Pick(0))
            .with("after", Val::Text(pages.max(1).to_string()));
        self.form8.push((f, FormWhat::R12(Dlg12::Into26)));
    }

    /// OK of Insert Into File: the other file with the pages, saved where the user says and
    /// opened; the picked file itself is not touched.
    pub(crate) fn into26_ok(&mut self, f: &Form) {
        let Some((name, target)) = self.m26.into.take() else {
            return;
        };
        let n = self.page_total();
        let pages: Vec<usize> = if f.pick("range") == 0 {
            (0..n).collect()
        } else {
            crate::editor_combine9::range_pages(&f.text("pages"), n)
        };
        if pages.is_empty() {
            let s = self.t("pdfEditor26.noPages");
            self.set_status(&s);
            return;
        }
        let place = f.pick("where");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let after = f.num("after", 1.0).max(1.0) as usize;
        // Their bookmarks come under one with the name of this document.
        let title = self.doc_name();
        let made = self
            .with_doc(|d| d.extract_pages_marked(&pages))
            .and_then(|part| {
                let mut d = PdfDocument::open(target, bo_pdfread::standard_fonts())?;
                let count = d.page_count();
                let at = match place {
                    0 => count,
                    1 => 0,
                    _ => after.min(count),
                };
                d.insert_file(at, &part, &title)?;
                d.save_full(bo_pdfread::SaveOptions::default())
            });
        match made {
            Ok(bytes) => self.push(ReaderRequest::SaveOpen { name, bytes }),
            Err(e) => self.set_status(&e),
        }
    }
}

#[cfg(test)]
#[path = "editor_menus26_tests.rs"]
mod tests;
