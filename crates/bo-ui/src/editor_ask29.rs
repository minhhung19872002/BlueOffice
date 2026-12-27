//! BlueEditor round 29: small dialogs of the round — renaming form fields of inserted pages,
//! leaving an unfinished action, Optimize Scanned PDF and Set Open Options (laid out as the
//! reference's, measured at 125 %: `docs/ui/REPORT-editor.md` round 29) — and the one way pages
//! of other files come into the document.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{
    button, combo, edit, group, label, label_on, radio, rlabel, Ctl, Form, On, Val,
};
use crate::editor_window::EditorWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dlg29 {
    /// Rename the form fields of the pages coming in?
    Names,
    /// Leave an action that is not complete?
    Leave,
    /// Something to know.
    Notice,
    /// Optimize Scanned PDF.
    Scan,
    /// Set Open Options.
    Open,
    /// Options of an index, and one of its lists.
    IndexOptions,
    IndexList(crate::editor_index29::List29),
    /// Create Folder, Information, Add Open Files and Regenerate TOC of a portfolio.
    FolioNew,
    FolioInfo,
    FolioTabs,
    FolioToc,
    /// Recognize the text of a signed document?
    Signed39,
}

/// Pages of another file on their way into the document.
#[derive(Debug, Clone)]
pub(crate) enum Put29 {
    /// Before page `at`; `None`: after the pages put in last.
    Insert { at: Option<usize>, name: String },
    /// At the end.
    Append { name: String },
    /// In place of `pages`: pages `pick` of the file (all: `None`).
    Replace {
        pages: Vec<usize>,
        pick: Option<Vec<usize>>,
    },
}

/// What is asked and waits for its answer.
#[derive(Debug, Default)]
pub(crate) struct Ask29 {
    waiting: std::collections::VecDeque<(Put29, Vec<u8>)>,
    /// Where pages put in after others go.
    next: usize,
}

impl Ask29 {
    /// Nothing waits for an answer.
    pub(crate) fn ready(&self) -> bool {
        self.waiting.is_empty()
    }
}

impl EditorWindow {
    /// Put pages of file `bytes` into the document. When they bring form fields with names the
    /// document uses, the user is asked first; the number of pages put in at once.
    pub(crate) fn put29(&mut self, what: Put29, bytes: Vec<u8>) -> Option<usize> {
        if !self.ask_put29.waiting.is_empty() {
            self.ask_put29.waiting.push_back((what, bytes));
            return None;
        }
        let pick = match &what {
            Put29::Replace { pick, .. } => pick.clone(),
            _ => None,
        };
        let clash = self
            .with_doc(|d| Ok(d.field_names_clash(&bytes, pick.as_deref())))
            .unwrap_or(false);
        if clash {
            self.ask_put29.waiting.push_back((what, bytes));
            self.ask_names29();
            return None;
        }
        self.put_now29(&what, &bytes)
    }

    fn put_now29(&mut self, what: &Put29, bytes: &[u8]) -> Option<usize> {
        let r = match what {
            Put29::Insert { at, name } => {
                let at = at.unwrap_or(self.ask_put29.next).min(self.page_total());
                self.doc_edit(|d| d.insert_file(at, bytes, name))
                    .map(|n| (at, n))
            }
            Put29::Append { name } => {
                let at = self.page_total();
                self.doc_edit(|d| d.insert_file(at, bytes, name))
                    .map(|n| (at, n))
            }
            Put29::Replace { pages, pick } => {
                let at = pages.first().copied().unwrap_or(0);
                self.doc_edit(|d| d.replace_pages(pages, bytes, pick.as_deref()))
                    .map(|n| (at, n))
            }
        };
        match r {
            Ok((at, n)) => {
                self.after_doc_edit();
                self.org.select_range(at, at + n.saturating_sub(1));
                self.ask_put29.next = at + n;
                match what {
                    Put29::Insert { name, .. } | Put29::Append { name } if !name.is_empty() => {
                        self.set_status(&format!("{name}: +{n}"));
                    }
                    Put29::Insert { .. } => {
                        let s = self.t("pdfEditor9.pagesInserted");
                        self.set_status(&s.replace("{{n}}", &n.to_string()));
                    }
                    _ => {}
                }
                Some(n)
            }
            Err(e) => {
                self.set_status(&e);
                None
            }
        }
    }

    /// "Rename the fields?" of the first file that waits.
    fn ask_names29(&mut self) {
        let text = self.t("pdfRound29.renameFields");
        let mut f = Form::new(
            self.t("pdfEditor8.insertPagesTitle"),
            (799.0, 202.0),
            vec![
                Ctl::Question { x: 45.0, y: 83.0 },
                label(80.0, 83.0, text),
                button(
                    "ok",
                    [500.0, 143.0, 123.0, 33.0],
                    self.t("pdfEditor.yes"),
                    On::Always,
                ),
                button(
                    "cancel",
                    [647.0, 143.0, 123.0, 33.0],
                    self.t("pdfEditor.no"),
                    On::Always,
                ),
            ],
        );
        f.default = "ok";
        self.form8.push((f, FormWhat::D29(Dlg29::Names)));
    }

    /// A question with OK and Cancel.
    pub(crate) fn ask29(&mut self, what: Dlg29, title: &str, text: &str) {
        let width = (crate::editor_form8::text_w(text, 14.4) + 110.0).max(560.0);
        let f = Form::new(
            self.t(title),
            (width, 190.0),
            vec![
                Ctl::Warn { x: 45.0, y: 83.0 },
                label(80.0, 83.0, text.to_owned()),
                button(
                    "ok",
                    [width - 290.0, 137.0, 123.0, 33.0],
                    self.t("pdfReader.ok"),
                    On::Always,
                ),
                button(
                    "cancel",
                    [width - 152.0, 137.0, 123.0, 33.0],
                    self.t("pdfReader.cancel"),
                    On::Always,
                ),
            ],
        );
        self.form8.push((f, FormWhat::D29(what)));
    }

    /// Something to know, with OK.
    pub(crate) fn show_notice30(&mut self, text: String) {
        self.notice36(self.t("pdfRound30.embedded"), text);
    }

    /// The same under another title.
    pub(crate) fn notice36(&mut self, title: String, text: String) {
        let width = (crate::editor_form8::text_w(&text, 14.4) + 110.0).max(420.0);
        let ok = [width - 152.0, 137.0, 123.0, 33.0];
        let mut f = Form::new(
            title,
            (width, 190.0),
            vec![
                Ctl::Info { x: 45.0, y: 83.0 },
                label(80.0, 83.0, text),
                button("ok", ok, self.t("pdfReader.ok"), On::Always),
            ],
        );
        f.default = "ok";
        self.form8.push((f, FormWhat::D29(Dlg29::Notice)));
    }

    /// Buttons of the round's dialogs; false when another dialog is on top.
    pub(crate) fn d29_button(&mut self, id: &str) -> bool {
        let Some((_, FormWhat::D29(what))) = self.form8.last() else {
            return false;
        };
        let what = *what;
        if !matches!(id, "ok" | "cancel") {
            match what {
                Dlg29::IndexOptions => self.index_list_button29(id),
                Dlg29::IndexList(l) => self.index_list_edit29(id, l),
                _ => true,
            };
            return true;
        }
        let Some((f, _)) = self.form8.pop() else {
            return true;
        };
        let yes = id == "ok";
        match what {
            // No: the pages stay out, as in the reference.
            Dlg29::Names => {
                if let Some((put, bytes)) = self.ask_put29.waiting.pop_front() {
                    if yes {
                        self.put_now29(&put, &bytes);
                    }
                }
                // The files that came meanwhile.
                for (put, bytes) in std::mem::take(&mut self.ask_put29.waiting) {
                    self.put29(put, bytes);
                }
            }
            Dlg29::Leave if yes => self.end_run29(),
            Dlg29::Signed39 if yes => self.run39(),
            Dlg29::Scan if yes => self.scan_ok29(&f),
            Dlg29::Open if yes => self.view_ok29(&f),
            Dlg29::IndexOptions if yes => self.index_options_ok29(&f),
            Dlg29::IndexList(l) if yes => self.index_list_ok29(l),
            Dlg29::FolioNew | Dlg29::FolioInfo | Dlg29::FolioTabs | Dlg29::FolioToc if yes => {
                self.folio_ok29(what, &f);
            }
            _ => {}
        }
        true
    }

    // ---- Optimize Scanned PDF ----

    pub(crate) fn open_scan29(&mut self) {
        let t = |k: &str| self.t(k);
        let n = self.page_total();
        let c = vec![
            group(t("pdfEditor8.pageRange"), [21.0, 60.0, 591.0, 158.0]),
            radio("range", 0, 44.0, 102.0, t("pdfRound29.currentPage")),
            radio("range", 1, 44.0, 144.0, t("pdfEditor8.allPages")),
            radio("range", 2, 44.0, 187.0, t("pdfEditor8.pagesColon")),
            edit("pages", [184.0, 172.0, 285.0, 33.0], On::If("range", 2)),
            Ctl::Info { x: 494.0, y: 191.0 },
            group(t("pdfRound29.optimization"), [21.0, 235.0, 591.0, 217.0]),
            label(44.0, 278.0, t("pdfRound29.colorGray")),
            combo(
                "color",
                [184.0, 265.0, 370.0, 33.0],
                vec!["JPEG".into(), t("pdfRound29.lossless")],
                On::Always,
            ),
            label(44.0, 326.0, t("pdfRound29.lowQuality")),
            Ctl::Slider {
                id: "quality",
                r: [184.0, 308.0, 295.0, 37.0],
            },
            label(482.0, 326.0, t("pdfRound29.highQuality")),
            label(44.0, 376.0, t("pdfRound29.monochrome")),
            combo(
                "mono",
                [184.0, 357.0, 370.0, 33.0],
                vec![
                    t("pdfRound29.jbig2"),
                    "CCITT Group 4".into(),
                    t("pdfRound29.lossless"),
                ],
                On::Always,
            ),
            label(44.0, 421.0, t("pdfRound30.deskew")),
            combo(
                "deskew",
                [184.0, 402.0, 370.0, 33.0],
                vec![t("pdfRound30.off"), t("pdfRound30.on")],
                On::Always,
            ),
            button(
                "ok",
                [267.0, 472.0, 123.0, 33.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [467.0, 472.0, 123.0, 33.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let mut f = Form::new(t("pdfRound29.scanTitle"), (635.0, 531.0), c)
            .with("range", Val::Pick(1))
            .with("deskew", Val::Pick(1))
            .with("pages", Val::Text(format!("1-{n}")))
            .with("quality", Val::Text("50%".into()));
        f.white = true;
        self.form8.push((f, FormWhat::D29(Dlg29::Scan)));
    }

    fn scan_ok29(&mut self, f: &Form) {
        use bo_pdfread::{ColorCompression, MonoCompression, Optimize10};
        let n = self.page_total();
        let pages = match f.pick("range") {
            0 => self
                .r
                .view()
                .map(crate::ReaderView::current_page)
                .into_iter()
                .collect(),
            2 => crate::editor_more::parse_pages(
                f.text("pages").trim().trim_end_matches(','),
                "all",
                n,
            ),
            _ => Vec::new(),
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let quality = f.num("quality", 50.0).clamp(5.0, 100.0) as u8;
        // Pictures of the pages only: fonts and the rest stay as they are.
        self.run_opt10(&Optimize10 {
            color_compression: match f.pick("color") {
                1 => ColorCompression::Zip,
                _ => ColorCompression::Jpeg,
            },
            jpeg_quality: quality,
            mono_compression: match f.pick("mono") {
                1 => MonoCompression::Ccitt4,
                2 => MonoCompression::Zip,
                _ => MonoCompression::Jbig2,
            },
            fonts: false,
            subset: false,
            pages,
            deskew: f.pick("deskew") == 1,
            ..Optimize10::default()
        });
    }

    // ---- Set Open Options ----

    pub(crate) fn open_view29(&mut self) {
        let t = |k: &str| self.t(k);
        let leave = || t("pdfRound29.leaveAsIs");
        let n = self.page_total();
        let mut lays: Vec<String> = (0..7).map(|i| t(&format!("pdfEditor12.lay{i}"))).collect();
        lays.push(leave());
        let mut mags: Vec<String> = (0..6).map(|i| t(&format!("pdfEditor12.mag{i}"))).collect();
        mags.extend(bo_pdfread::ZOOMS.iter().map(|z| format!("{z}%")));
        let mut c = vec![
            group(t("pdfEditor12.layoutDest"), [15.0, 54.0, 431.0, 252.0]),
            group(t("pdfRound29.openAction"), [454.0, 54.0, 431.0, 252.0]),
            group(t("pdfEditor12.windowOptions"), [15.0, 325.0, 431.0, 184.0]),
            group(t("pdfEditor12.uiOptions"), [454.0, 325.0, 431.0, 184.0]),
            label(27.0, 281.0, t("pdfEditor12.pageLayout")),
            combo("layout", [235.0, 265.0, 200.0, 28.0], lays, On::Always),
            Ctl::Check {
                id: "keepOpen",
                x: 466.0,
                y: 89.0,
                label: leave(),
                on: On::Always,
            },
            label_on(
                466.0,
                128.0,
                t("pdfRound29.pageNumber"),
                On::IfNot("keepOpen", 1),
            ),
            edit(
                "page",
                [568.0, 113.0, 135.0, 28.0],
                On::IfNot("keepOpen", 1),
            ),
            label(715.0, 128.0, format!("/   {n}")),
            label_on(
                466.0,
                167.0,
                t("pdfEditor12.magnification"),
                On::IfNot("keepOpen", 1),
            ),
            combo(
                "mag",
                [676.0, 153.0, 198.0, 28.0],
                mags,
                On::IfNot("keepOpen", 1),
            ),
        ];
        for (k, l) in [
            t("pdfEditor12.nav0"),
            t("pdfEditor12.nav1"),
            t("pdfEditor12.nav2"),
            t("pdfEditor12.nav4"),
            leave(),
        ]
        .into_iter()
        .enumerate()
        {
            #[allow(clippy::cast_precision_loss)]
            let y = 91.0 + 37.8 * k as f32;
            c.push(radio("nav", k, 27.0, y, l));
        }
        for (id, key, x, y) in FLAGS29 {
            c.push(rlabel(x - 6.0, y, format!("{}:", t(key)), On::Always));
            let items = vec![t("pdfProps.yes"), t("pdfProps.no"), leave()];
            c.push(combo(id, [x, y - 14.0, 200.0, 28.0], items, On::Always));
        }
        c.push(button(
            "ok",
            [694.0, 519.0, 91.0, 28.0],
            t("pdfReader.ok"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [794.0, 519.0, 91.0, 28.0],
            t("pdfReader.cancel"),
            On::Always,
        ));
        let mut f = Form::new(t("pdfRound29.openTitle"), (901.0, 563.0), c)
            .with("nav", Val::Pick(4))
            .with("layout", Val::Pick(7))
            .with("keepOpen", Val::Pick(1))
            .with("page", Val::Text("1".into()))
            .with("mag", Val::Pick(1));
        for (id, ..) in FLAGS29 {
            f.set(id, Val::Pick(2));
        }
        self.form8.push((f, FormWhat::D29(Dlg29::Open)));
    }

    fn view_ok29(&mut self, f: &Form) {
        let n = self.page_total();
        let Some(mut v) = self.r.view().map(|v| v.doc().initial_view()) else {
            return;
        };
        let before = v.clone();
        if let Some(k) = [0, 1, 2, 4].get(f.pick("nav")) {
            v.navigation = *k;
        }
        if f.pick("layout") < 7 {
            v.layout = f.pick("layout");
        }
        if f.pick("keepOpen") != 1 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let page = f.num("page", 1.0).max(1.0) as usize;
            v.page = page.min(n.max(1)) - 1;
            v.magnification = f.pick("mag");
        }
        for (id, flag) in [
            ("resize", &mut v.resize_window),
            ("center", &mut v.center_window),
            ("full", &mut v.full_screen),
            ("title", &mut v.display_title),
            ("menubar", &mut v.hide_menubar),
            ("toolbars", &mut v.hide_toolbars),
            ("controls", &mut v.hide_window_controls),
        ] {
            match f.pick(id) {
                0 => *flag = true,
                1 => *flag = false,
                _ => {}
            }
        }
        if v == before {
            return;
        }
        match self.doc_edit(|d| d.set_initial_view(&v)) {
            Ok(()) => self.after_doc_edit(),
            Err(e) => self.set_status(&e),
        }
    }
}

/// Yes / No / Leave As Is boxes of Set Open Options: value, label, place.
const FLAGS29: [(&str, &str, f32, f32); 7] = [
    ("resize", "pdfEditor12.resizeWindow", 235.0, 361.0),
    ("center", "pdfEditor12.centerWindow", 235.0, 402.0),
    ("full", "pdfEditor12.fullScreen", 235.0, 443.0),
    ("title", "pdfEditor12.displayTitle", 235.0, 484.0),
    ("menubar", "pdfEditor12.hideMenubar", 674.0, 361.0),
    ("toolbars", "pdfEditor12.hideToolbars", 674.0, 402.0),
    ("controls", "pdfEditor12.hideControls", 674.0, 443.0),
];
