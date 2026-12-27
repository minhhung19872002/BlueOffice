//! BlueReader round 5 (a child of `reader_window`): the commands the reference reader offers
//! that were drawn grey before — Fill & Sign (a contextual tab with text, check / cross marks,
//! dot, line and a signature picture placed on the page as comments), Sign & Certify (PAdES
//! through `bo-sign` with a .p12 / .pfx digital ID, optional time-stamp), Time Stamp Document
//! (a document time-stamp), Validate enabled once a signature on the page is selected, the
//! Comment tab's Summarize Comments / Import / Export column (summary PDF, FDF and XFDF) and
//! File (a file attached on the page); Reset Form greyed when the document has no form.
use super::{inside, ReaderRequest, ReaderWindow};
use crate::dialog::{Dialog, DialogButton, DialogKind};
use crate::popup::{Choice, MenuItem};
use crate::{Input, Painter, TextMeasure};
use bo_pdfread::{FieldKind, Markup, MarkupKind, SummaryLabels};
use bo_render::{PathSeg, Rgba};
use std::cell::Cell;

/// Index of the Fill & Sign contextual tab (after Help).
pub(crate) const FILL_TAB: usize = 7;

/// Paths of the outline items marked open (`/Count` > 0), to start expanded.
pub(crate) fn open_items(
    items: &[bo_pdfread::OutlineItem],
    path: &mut Vec<usize>,
    out: &mut std::collections::HashSet<Vec<usize>>,
) {
    for (i, it) in items.iter().enumerate() {
        path.push(i);
        if it.open && !it.children.is_empty() {
            out.insert(path.clone());
            open_items(&it.children, path, out);
        }
        path.pop();
    }
}

/// Icons of the text-markup grid (drawn larger).
pub(crate) fn markup_icon(name: &str) -> bool {
    matches!(
        name,
        "highlight" | "underline" | "strikeout" | "squiggly" | "replaceText" | "insertText"
    )
}

/// What a click on the page places in Fill & Sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fill {
    Text,
    Check,
    Cross,
    Dot,
    Line,
}

/// What an open dialog of the additions asks.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Ask {
    /// The document opens a web address: allow it?
    Url(String),
    /// Text for Fill & Sign at a page point.
    FillText(usize, [f32; 2]),
    /// Time-stamp server for Time Stamp Document.
    Stamp,
    /// The password of a file to open.
    OpenPassword(std::path::PathBuf),
    /// An entry of the information dictionary (File › Properties, `file27::INFO`).
    Info(usize),
}

/// What the Form tab needs to know of a document.
#[derive(Debug, Default, Clone, Copy)]
struct FormFacts {
    fields: bool,
    /// A field is worked out from others (§12.6.4.16, `/AA /C` or `/CO`).
    calculates: bool,
    static_xfa: bool,
    /// A signature allows no change.
    sealed: bool,
    /// It holds a signature made.
    signed: bool,
}

/// A document state: bytes address and length, edit count.
type DocKey = (usize, usize, u32);

/// State of the round 5 additions.
#[derive(Default)]
pub(crate) struct Tabs5 {
    /// The Fill & Sign tab is shown.
    pub(crate) fill_mode: bool,
    /// The Fill & Sign tool.
    pub(crate) fill: Option<Fill>,
    /// File tool: the next click on a page asks for the file to attach.
    pub(crate) attach: bool,
    /// Where the picked file goes.
    attach_at: Option<(usize, [f32; 2])>,
    /// A dialog and what it asks.
    pub(super) dialog: Option<(Dialog, Ask)>,
    /// The signature field selected on the page (page, rect, name).
    pub(crate) sig_selected: Option<(usize, [f32; 4], String)>,
    /// `key_base` of the tab that signature is in.
    pub(crate) sig_tab: usize,
    /// File › Properties.
    pub(crate) props: Option<super::props5::Props>,
    /// The File page (backstage).
    pub(crate) backstage: Option<super::bs5::Backstage>,
    /// Bookmarks panel: search text, its box has the keyboard, text size step, tool boxes,
    /// the tool under the pointer, the search box.
    pub(crate) bm_search: String,
    pub(crate) bm_focus: bool,
    pub(crate) bm_font: f32,
    pub(crate) bm_tools: Vec<(&'static str, [f32; 4])>,
    pub(crate) bm_hover: Option<&'static str>,
    pub(crate) bm_search_box: [f32; 4],
    /// Whether the document has form fields / signatures, for the bytes and edit count it
    /// was worked out for.
    facts: Cell<Option<(DocKey, FormFacts)>>,
}

impl ReaderWindow {
    /// Items of the Fill & Sign contextual tab, after Hand and Select.
    pub(crate) fn fill_items() -> Vec<(&'static str, super::Kind)> {
        use super::Kind::{Big, Sep, Small};
        // Round 11, as the reference's tab: the signature gallery, Manage Signatures, Keep
        // Tool Selected, Apply All Signatures | Add Text, Comb Field, Predefined Text | the
        // marks in a 3 × 2 grid | Close.
        vec![
            ("sep1", Sep),
            ("fill.gallery", Big("", "", false)),
            ("fill.manage", Big("manageSig", "pdfFill.manage", false)),
            ("fill.keep", Big("pin", "pdfFill.keep", false)),
            ("fill.applyAll", Big("applySigs", "pdfFill.applyAll", false)),
            ("sep2", Sep),
            ("fill.text", Big("addText", "pdfFill.addText", false)),
            ("fill.comb", Big("combField", "pdfFill.comb", false)),
            ("menu.fillPredef", Big("predefText", "pdfFill.predef", true)),
            ("sep3", Sep),
            ("fill.check", Small("check")),
            ("fill.line", Small("dash31")),
            ("fill.cross", Small("cross")),
            ("fill.box", Small("box")),
            ("fill.dot", Small("dot")),
            ("sep4", Sep),
            ("fill.close", Big("leave31", "pdfFill.close", false)),
        ]
    }

    /// The Comment tab's right end like the reference's: Summarize Comments / Import / Export
    /// as a column of labelled rows, then a column of three small icons.
    pub(crate) fn comment_rows() -> Vec<(&'static str, super::Kind)> {
        use super::Kind::{Row, Sep};
        vec![
            ("sep4", Sep),
            (
                "comment.summarize",
                Row("summarize", "pdfComment.summarize", false),
            ),
            (
                "comment.import",
                Row("importComments", "pdfComment.import", false),
            ),
            (
                "menu.commentExport",
                Row("exportComments", "pdfComment.export", true),
            ),
            ("panel.comments", Row("commentList", "", false)),
            ("menu.commentOptions", Row("commentOptions", "", true)),
            ("comment.keep", Row("pin", "", false)),
        ]
    }

    /// Enabled state of the additions' controls (`None`: not one of them).
    pub(crate) fn tabs5_enabled(&self, id: &str) -> Option<bool> {
        match id {
            // Validate is there for a signed document, with a signature selected or not; a
            // signature alone makes a form that can be exported (measured, round 33).
            "prot.validate" => Some(self.form_facts().signed),
            "form.exportMenu" | "form.export" => {
                let f = self.form_facts();
                Some(f.fields || f.signed)
            }
            "form.reset" | "form.import" | "form.importData" | "form.settings" => {
                Some(self.has_form())
            }
            "form.calcOrder" => Some(self.form_facts().calculates),
            "form.xfa" => Some(self.form_facts().static_xfa),
            _ => None,
        }
    }

    /// Controls shown pressed.
    pub(crate) fn tabs5_on(&self, id: &str) -> bool {
        let fill = |f| self.tabs5.fill == Some(f);
        match id {
            "fill.text" => fill(Fill::Text),
            "fill.check" => fill(Fill::Check),
            "fill.cross" => fill(Fill::Cross),
            "fill.dot" => fill(Fill::Dot),
            "fill.line" => fill(Fill::Line),
            "comment.file" => self.tabs5.attach,
            "comment.keep" => self.one_shot19().is_some_and(|t| self.kept19(t)),
            "prot.fillSign" => self.tabs5.fill_mode,
            _ => false,
        }
    }

    /// The document has form fields (worked out once per document state).
    pub(crate) fn has_form9(&self) -> bool {
        self.has_form()
    }

    fn has_form(&self) -> bool {
        self.form_facts().fields
    }

    /// A signature of the active document allows no change (worked out once).
    pub(crate) fn sealed32(&self) -> bool {
        self.form_facts().sealed
    }

    fn form_facts(&self) -> FormFacts {
        let Some(t) = self.tabs.get(self.active) else {
            return FormFacts::default();
        };
        let doc = t.view.doc();
        let (file, len) = doc.bytes_key();
        let key = (file, len, doc.edit_count());
        if let Some((k, v)) = self.tabs5.facts.get() {
            if k == key {
                return v;
            }
        }
        let fields = !doc.form_fields().is_empty();
        let v = FormFacts {
            fields,
            calculates: fields
                && !(doc.calculation_order().is_empty() && doc.calculations().is_empty()),
            static_xfa: doc.xfa_kind() == bo_pdfread::XfaKind::Static,
            sealed: doc.sealed(),
            signed: doc.has_signature(),
        };
        self.tabs5.facts.set(Some((key, v)));
        v
    }

    fn ask(&mut self, title: &str, fields: Vec<(String, String)>, what: Ask, m: &dyn TextMeasure) {
        let mut d = Dialog::new(
            DialogKind::Comment,
            title.to_owned(),
            fields,
            vec![
                (self.t("pdfReader.ok"), DialogButton::Ok),
                (self.t("pdfPrint.cancel"), DialogButton::Cancel),
            ],
            Vec::new(),
        );
        d.layout(m, self.size, self.scale);
        self.tabs5.dialog = Some((d, what));
    }

    /// Type an entry of the document's description (File › Properties).
    pub(super) fn ask_info27(&mut self, k: usize) {
        let Some((key, label, _)) = super::file27::INFO.get(k) else {
            return;
        };
        let Some(info) = self.view().map(|v| v.doc().doc_info()) else {
            return;
        };
        let fields = vec![(self.t(label), super::file27::info_value(&info, key))];
        let title = self.t("pdfProps.menu");
        let m = &crate::editor_window::Estimate;
        self.ask(&title, fields, Ask::Info(k), m);
    }

    /// A file needs a password to open: ask for it.
    pub(crate) fn password_needed25(&mut self, path: &std::path::Path) {
        if self.certified36(path) {
            return;
        }
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let title = format!("{name}: {}", self.t("pdfEditor.passwordProtected"));
        let fields = vec![(self.t("pdfEditor.enterPassword"), String::new())];
        let what = Ask::OpenPassword(path.to_path_buf());
        self.ask(&title, fields, what, &crate::editor_window::Estimate);
        if let Some((d, w)) = self.tabs5.dialog.take() {
            self.tabs5.dialog = Some((d.with_secret(&[0]), w));
        }
    }

    fn set_fill(&mut self, f: Fill) {
        self.tabs5.fill = if self.tabs5.fill == Some(f) {
            None
        } else {
            Some(f)
        };
        self.tabs5.attach = false;
        if self.tabs5.fill.is_some() {
            self.status = self.t("pdfFill.place");
        }
    }

    fn close_fill(&mut self, m: &dyn TextMeasure) {
        self.tabs5.fill = None;
        self.set_fill_tab33(false, m);
    }

    /// Commands of the additions; `true` when `cmd` was one.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn command_tabs5(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        match cmd {
            "prot.fillSign" => {
                if self.tabs5.fill_mode && self.fill_tab33() == Some(self.ribbon_tab) {
                    self.close_fill(m);
                } else {
                    self.set_fill_tab33(true, m);
                }
            }
            "fill.close" => self.close_fill(m),
            "menu.clipboard" => {
                // The reference's Clipboard menu: Cut and Paste grey in a reader, Copy grey
                // without a selection.
                let selected = self.view().is_some_and(|v| v.selection().is_some());
                let items = [
                    ("edit.cut", "pdfHome.cut", false),
                    ("edit.copy", "pdfReader.copy", selected),
                    ("edit.paste", "pdfHome.paste", false),
                    ("edit.selectAll", "pdfHome.selectAll", true),
                ]
                .iter()
                .map(|(cmd, key, on)| MenuItem {
                    label: self.t(key),
                    choice: Choice::Command(if *on {
                        (*cmd).to_owned()
                    } else {
                        String::new()
                    }),
                    checked: false,
                    dim: !on,
                })
                .collect();
                let r = self.control_rect("menu.clipboard").unwrap_or([0.0; 4]);
                let menu = self
                    .reader_menu(items, r)
                    .with_decor(
                        vec![Some("cut"), Some("copy"), Some("paste"), Some("selectAll")],
                        Vec::new(),
                    )
                    .with_icon_fn(self.icon_fn26());
                self.menu = Some((menu, "menu.clipboard"));
            }
            "edit.selectAll" => {
                let ctrl = crate::Mods {
                    ctrl: true,
                    shift: false,
                    alt: false,
                };
                self.key(crate::Key::Letter('a'), ctrl, m);
            }
            "fill.text" => self.set_fill(Fill::Text),
            "fill.check" => self.set_fill(Fill::Check),
            "fill.cross" => self.set_fill(Fill::Cross),
            "fill.dot" => self.set_fill(Fill::Dot),
            "fill.line" => self.set_fill(Fill::Line),
            // A signature picture placed like a custom stamp.
            "fill.sign" => self.requests.push(ReaderRequest::PickFile {
                purpose: "stamp".into(),
                filters: vec![(self.t("pdfComment.images"), "*.png;*.jpg;*.jpeg".into())],
            }),
            "comment.file" => {
                self.tabs5.attach = !self.tabs5.attach;
                self.tabs5.fill = None;
                if self.tabs5.attach {
                    self.status = self.t("pdfComment.fileClick");
                }
            }
            "comment.summarize" => self.summarize(),
            "comment.import" => self.requests.push(ReaderRequest::PickFile {
                purpose: "comments".into(),
                filters: vec![
                    (self.t("pdfComment.commentFiles"), "*.fdf;*.xfdf".into()),
                    (self.t("pdfComment.allFiles"), "*.*".into()),
                ],
            }),
            "menu.commentExport" => {
                let items = [
                    ("comment.exportFdf", "pdfComment.exportFdf"),
                    ("comment.exportXfdf", "pdfComment.exportXfdf"),
                ];
                self.menu_here(&items, "menu.commentExport");
            }
            "menu.commentOptions" => {
                // The editor's comment tools have their properties in its Format pane.
                let props = if self.profile.is_some() {
                    "cmt8.props"
                } else {
                    "draw.props"
                };
                let items = [
                    (props, "pdfDraw.properties"),
                    ("panel.comments", "pdfComment.list"),
                ];
                self.menu_here(&items, "menu.commentOptions");
            }
            "comment.exportFdf" | "comment.exportXfdf" => self.export_comments(cmd),
            c if c.starts_with("bm.") => return self.bookmark_command(c),
            "file.properties" => self.open_properties(),
            "prot.timestamp" => {
                let fields = vec![(self.t("pdfSign.server"), String::new())];
                let title = self.t("pdfProtect.timestamp");
                self.ask(&title, fields, Ask::Stamp, m);
            }
            _ => return false,
        }
        true
    }

    fn menu_here(&mut self, items: &[(&str, &str)], id: &'static str) {
        let items = items
            .iter()
            .map(|(cmd, key)| MenuItem {
                label: self.t(key),
                choice: Choice::Command((*cmd).to_owned()),
                checked: false,
                dim: false,
            })
            .collect();
        let r = self.control_rect(id).unwrap_or([0.0; 4]);
        self.menu = Some((self.reader_menu(items, r), id));
    }

    fn stem(&self) -> String {
        self.tabs.get(self.active).map_or_else(
            || "document".into(),
            |t| {
                t.name
                    .strip_suffix(".pdf")
                    .or_else(|| t.name.strip_suffix(".PDF"))
                    .unwrap_or(&t.name)
                    .to_owned()
            },
        )
    }

    /// Summarize Comments: the summary opens as a new document.
    fn summarize(&mut self) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let file = t.name.clone();
        let s = &self.strings;
        let labels = SummaryLabels {
            title: s.fmt("pdfComment.summaryTitle", &[("file", "{file}")]),
            page: s.fmt("pdfComment.summaryPage", &[("n", "{n}")]),
            number: s.get("pdfComment.summaryNumber").to_owned(),
            author: s.get("pdfComment.summaryAuthor").to_owned(),
            subject: s.get("pdfComment.summarySubject").to_owned(),
            date: s.get("pdfComment.summaryDate").to_owned(),
        };
        match t.view.doc().comment_summary(&file, &labels) {
            Ok(bytes) => {
                let name = format!("{}_summary.pdf", self.stem());
                self.requests
                    .push(ReaderRequest::OpenDocument { name, bytes });
            }
            Err(e) => self.status = e,
        }
    }

    fn export_comments(&mut self, cmd: &str) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let doc = t.view.doc();
        let (ext, bytes) = if cmd == "comment.exportFdf" {
            match doc.export_fdf_threads(&t.name, None) {
                Ok(b) => ("fdf", b),
                Err(e) => {
                    self.status = e;
                    return;
                }
            }
        } else {
            ("xfdf", doc.export_xfdf_threads(&t.name).into_bytes())
        };
        let name = format!("{}.{ext}", self.stem());
        self.requests.push(ReaderRequest::SaveBytes { name, bytes });
    }

    /// A file the host read for the additions (`comments`, `certificate`, `attach`).
    pub fn file_picked5(&mut self, purpose: &str, path: &std::path::Path, bytes: &[u8]) -> bool {
        match purpose {
            "comments" => {
                let Some(t) = self.tabs.get_mut(self.active) else {
                    return true;
                };
                match t.view.doc_mut().import_comment_threads(bytes) {
                    Ok(n) => {
                        self.status = self
                            .strings
                            .fmt("pdfComment.imported", &[("n", &n.to_string())]);
                    }
                    Err(e) => self.status = e,
                }
                self.document_changed();
            }
            "attach" => {
                let Some((page, p)) = self.tabs5.attach_at.take() else {
                    return true;
                };
                let name = path
                    .file_name()
                    .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
                let m = Markup {
                    kind: MarkupKind::File(name.clone(), bytes.to_vec()),
                    page,
                    rect: [p[0], p[1], p[0] + 14.0, p[1] + 20.0],
                    points: Vec::new(),
                    color: [0x1f, 0x5f, 0xbf],
                    opacity: 1.0,
                    width: 1.0,
                    author: self.author.clone(),
                    contents: name,
                    font_size: 12.0,
                };
                self.add_markup5(&m);
            }
            _ => return false,
        }
        true
    }

    fn add_markup5(&mut self, m: &Markup) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        if let Err(e) = t.view.doc_mut().add_markup(m) {
            self.status = e;
        }
        self.document_changed();
    }

    /// Place the Fill & Sign mark at a page point.
    pub(crate) fn place_fill(&mut self, f: Fill, page: usize, x: f32, y: f32, m: &dyn TextMeasure) {
        let base = Markup {
            kind: MarkupKind::Pencil,
            page,
            rect: [x, y, x + 1.0, y + 1.0],
            points: Vec::new(),
            color: [0, 0, 0],
            opacity: 1.0,
            width: 1.5,
            author: self.author.clone(),
            contents: String::new(),
            font_size: 12.0,
        };
        // Marks are 18 points square (33 device px at 137 %, round 11), centred on the click like
        // the reference's.
        let (l, t, s) = (x - 9.0, y - 9.0, 18.0);
        match f {
            Fill::Text => {
                let title = self.t("pdfFill.text");
                let fields = vec![(self.t("pdfForm.value"), String::new())];
                self.ask(&title, fields, Ask::FillText(page, [x, y]), m);
            }
            Fill::Check => self.add_markup5(&Markup {
                points: vec![
                    [l + 1.0, t + s * 0.55],
                    [l + s * 0.4, t + s - 1.5],
                    [l + s - 1.0, t + 1.5],
                ],
                width: 2.0,
                ..base
            }),
            Fill::Cross => {
                for pts in [
                    [[l + 1.5, t + 1.5], [l + s - 1.5, t + s - 1.5]],
                    [[l + s - 1.5, t + 1.5], [l + 1.5, t + s - 1.5]],
                ] {
                    self.add_markup5(&Markup {
                        kind: MarkupKind::Line,
                        points: pts.to_vec(),
                        width: 2.0,
                        ..base.clone()
                    });
                }
            }
            Fill::Dot => self.add_markup5(&Markup {
                kind: MarkupKind::Ellipse,
                rect: [x - 4.0, y - 4.0, x + 4.0, y + 4.0],
                width: 4.0,
                ..base
            }),
            Fill::Line => self.add_markup5(&Markup {
                kind: MarkupKind::Line,
                points: vec![[x - 11.0, y], [x + 11.0, y]],
                width: 2.0,
                ..base
            }),
        }
    }

    /// A link to a web address: ask before opening it, like the reference's security warning.
    pub(crate) fn confirm_url(&mut self, url: String, m: &dyn TextMeasure) {
        let mut d = Dialog::new(
            DialogKind::Comment,
            self.t("pdfLink.title"),
            Vec::new(),
            vec![
                (self.t("pdfLink.allow"), DialogButton::Ok),
                (self.t("pdfLink.block"), DialogButton::Cancel),
            ],
            vec![self.t("pdfLink.ask"), url.clone()],
        );
        d.layout(m, self.size, self.scale);
        self.tabs5.dialog = Some((d, Ask::Url(url)));
    }

    fn answer(&mut self, what: Ask, values: &[String]) {
        let get = |i: usize| values.get(i).cloned().unwrap_or_default();
        match what {
            Ask::Url(u) => self.requests.push(ReaderRequest::OpenUrl(u)),
            Ask::FillText(page, p) => {
                let text = get(0);
                if text.trim().is_empty() {
                    return;
                }
                let m = Markup {
                    kind: MarkupKind::Typewriter,
                    page,
                    // The text's first line sits on the click like the reference's.
                    rect: [p[0], p[1] - 8.0, p[0] + 1.0, p[1] - 7.0],
                    points: Vec::new(),
                    color: [0, 0, 0],
                    opacity: 1.0,
                    width: 1.0,
                    author: self.author.clone(),
                    contents: text,
                    font_size: 12.0,
                };
                self.add_markup5(&m);
            }
            Ask::OpenPassword(path) => self.requests.push(ReaderRequest::OpenWithPassword {
                path,
                password: get(0),
            }),
            Ask::Info(k) => self.set_info27(k, &get(0)),
            Ask::Stamp => {
                let url = get(0).trim().to_owned();
                if url.is_empty() {
                    return;
                }
                if let Err(e) = self.time_stamp(&url) {
                    self.status = e;
                }
            }
        }
    }

    fn time_stamp(&mut self, url: &str) -> Result<(), String> {
        let file = super::ids25::sign32::FileBytes(self.signable25()?);
        let client = tsa_client(url);
        let tail =
            bo_sign::pdf::document_timestamp_parts(&file, &client).map_err(|e| e.to_string())?;
        let name = format!("{}-timestamped.pdf", self.stem());
        self.requests.push(ReaderRequest::SaveOpenParts {
            name,
            parts: file.0.followed_by(tail),
        });
        Ok(())
    }

    /// The signature field under a window point.
    fn signature_at(&self, x: f32, y: f32) -> Option<(usize, [f32; 4], String)> {
        let t = self.tabs.get(self.active)?;
        let (page, px, py) = t.view.window_to_doc(x, y)?;
        t.view
            .doc()
            .form_fields()
            .into_iter()
            .find(|f| {
                f.kind == FieldKind::Signature
                    && f.page == page
                    && px >= f.rect[0]
                    && px <= f.rect[2]
                    && py >= f.rect[1]
                    && py <= f.rect[3]
            })
            .map(|f| (f.page, f.rect, f.name))
    }

    /// Document Properties or a dialog of the signature tools is open.
    pub(crate) fn dialog_open5(&self) -> bool {
        self.tabs5.props.is_some() || self.tabs5.dialog.is_some()
    }

    /// Input of the additions first: `Some(redraw)` when handled.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn route_tabs5(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if let Some(r) = self.route_props(input) {
            return Some(r);
        }
        if self.tabs5.dialog.is_none() {
            if let Some(r) = self.route_backstage(input, m) {
                return Some(r);
            }
        }
        if self.tabs5.dialog.is_none() {
            if let Some(r) = self.route_bookmarks(input, m) {
                return Some(r);
            }
        }
        if let Some((d, _)) = self.tabs5.dialog.as_mut() {
            let done = match input {
                Input::Text(s) => {
                    d.text(s);
                    None
                }
                Input::Key(k, mods) => d.key(*k, *mods),
                Input::Press { x, y, .. } => d.press(*x, *y),
                Input::Move { x, y } => {
                    d.hover(*x, *y);
                    None
                }
                Input::Resize { .. } | Input::Scale(_) => return None,
                _ => None,
            };
            if let Some(b) = done {
                if let Some((d, what)) = self.tabs5.dialog.take() {
                    if b == DialogButton::Ok {
                        let values = d.values();
                        self.answer(what, &values);
                        values.into_iter().for_each(crate::pdf_ids25::wipe);
                    }
                }
            }
            return Some(true);
        }
        let area = self.doc_rect;
        // Fill & Sign and File tools: a click on a page.
        if self.tabs5.fill.is_some() || self.tabs5.attach {
            match *input {
                Input::Press { x, y, .. } if inside(area, x, y) => {
                    let hit = self
                        .tabs
                        .get(self.active)
                        .and_then(|t| t.view.window_to_doc(x, y));
                    if let Some((page, px, py)) = hit {
                        if self.tabs5.attach {
                            self.tabs5.attach_at = Some((page, [px, py]));
                            self.tabs5.attach = self.kept19("comment.file");
                            self.requests.push(ReaderRequest::PickFile {
                                purpose: "attach".into(),
                                filters: vec![(self.t("pdfComment.allFiles"), "*.*".into())],
                            });
                        } else if let Some(f) = self.tabs5.fill {
                            self.place_fill(f, page, px, py, m);
                        }
                    }
                    return Some(true);
                }
                Input::Release { .. } | Input::Drag { .. }
                    if inside(area, self.pointer.0, self.pointer.1) =>
                {
                    return Some(true);
                }
                Input::Key(crate::Key::Escape, _) => {
                    self.tabs5.fill = None;
                    self.tabs5.attach = false;
                    self.status.clear();
                    return Some(true);
                }
                _ => {}
            }
        }
        // Selecting a signature on the page.
        if let Input::Press { x, y, .. } = *input {
            if inside(area, x, y) && self.tool == super::Tool::Hand {
                let sel = self.signature_at(x, y);
                let had = self.selected_signature().is_some();
                self.tabs5.sig_selected = sel;
                self.tabs5.sig_tab = self.tabs.get(self.active).map_or(0, |t| t.key_base);
                if self.tabs5.sig_selected.is_some() {
                    return Some(true);
                }
                if had {
                    // Fall through to the usual press with the selection cleared.
                    return None;
                }
            }
        }
        None
    }

    /// The signature selected in the shown document (another tab keeps its own to itself).
    pub(crate) fn selected_signature(&self) -> Option<&(usize, [f32; 4], String)> {
        let key = self.tabs.get(self.active)?.key_base;
        self.tabs5
            .sig_selected
            .as_ref()
            .filter(|_| self.tabs5.sig_tab == key)
    }

    /// The selected signature and the signature box being dragged.
    pub(crate) fn paint_tabs5(&self, p: &mut dyn Painter) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let d = self.doc_rect;
        let accent = self.theme.accent;
        p.push_clip(d[0], d[1], d[2], d[3]);
        if let Some((page, r, _)) = self.selected_signature() {
            if let Some(w) = t.view.doc_rect_to_window(*page, *r) {
                frame(p, w, accent, false);
            }
        }
        p.pop_clip();
    }

    /// The additions' dialog, over everything else.
    pub(crate) fn paint_tabs5_dialog(&mut self, p: &mut dyn Painter) {
        use super::access32::Own;
        self.heard31(Own::File, p, |w, p| w.paint_reader_backstage(p));
        if self.tabs5.backstage.is_some() {
            self.paint_skins29(p);
        }
        self.heard31(Own::Props, p, |w, p| w.paint_doc_props(p));
        if let Some((d, _)) = &self.tabs5.dialog {
            d.paint(p, &self.theme, self.size, true);
        }
    }
}

/// A box in the accent colour (filled lightly when `fill`).
fn frame(p: &mut dyn Painter, r: [f32; 4], accent: Rgba, fill: bool) {
    if fill {
        p.fill_rect(
            r[0],
            r[1],
            r[2],
            r[3],
            Rgba(accent.0, accent.1, accent.2, 30),
        );
    }
    let (x0, y0, x1, y1) = (
        r[0].round() + 0.5,
        r[1].round() + 0.5,
        (r[0] + r[2]).round() - 0.5,
        (r[1] + r[3]).round() - 0.5,
    );
    p.path(
        &[
            PathSeg::M(x0, y0),
            PathSeg::L(x1, y0),
            PathSeg::L(x1, y1),
            PathSeg::L(x0, y1),
            PathSeg::Z,
        ],
        None,
        Some((accent, 1.0)),
    );
}

fn tsa_client(url: &str) -> bo_sign::http::HttpTimestampClient {
    bo_sign::http::HttpTimestampClient::new(
        url.to_owned(),
        Box::new(bo_sign::http::UreqTransport::new(
            std::time::Duration::from_secs(20),
        )),
    )
}
