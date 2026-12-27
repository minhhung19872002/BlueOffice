//! The Portfolio tab of the ribbon (round 29; shown while a portfolio is open, as in the
//! reference) and what the views of `editor_portfolio` keep: the pictures of the files, the
//! preview, the small dialogs. Files come from disk, a folder with its folders, the open
//! documents, the clipboard's picture or a web page whose address the user types.
use crate::editor_ask29::Dlg29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, edit, label, Ctl, Form, On, Val};
use crate::editor_portfolio::{size_label, Entry29, PortfolioView};
use crate::editor_rail30::Rail30;
use crate::editor_window::{EditorWindow, Estimate, TABS};
use crate::filejobs28::{changed, now28};
use crate::reader_view::{Fit, Layout, PdfStore, ReaderView};
use crate::reader_window::{prepare_view29, Kind, ReaderRequest};
use bo_pdfread::{ContentsLine, FolioView, PdfDocument};
use std::path::Path;

/// Label of the contextual tab.
pub(crate) const TAB: &str = "pdfRound29.folioTab";

/// Most files and folders of a disk folder taken at once, how deep, and the largest file whose
/// picture is made without being asked for.
const MOST: usize = 2000;
const DEEP: usize = 16;
const LARGE: usize = 60 << 20;
/// Pictures of files kept.
const CARDS: usize = 24;

/// Where the preview is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pane29 {
    Right,
    Bottom,
    Off,
}

/// A PDF drawn in the views, its pictures' keys starting at `base`.
pub(crate) struct Card29 {
    file: usize,
    pub(crate) view: ReaderView,
    pub(crate) base: usize,
}

/// What the preview shows.
#[derive(Default)]
pub(crate) enum Preview29 {
    #[default]
    Nothing,
    Unknown,
    Locked,
    Text(Vec<String>),
    Doc(Box<Card29>),
}

/// A change of the preview, made with the next frame.
#[derive(Default)]
enum Pending29 {
    #[default]
    Keep,
    Show(Option<Entry29>),
}

#[derive(Default)]
pub(crate) struct Folio29 {
    /// The document (its first key) all this is of.
    tab: Option<usize>,
    /// Portfolios of the other tabs.
    others: Vec<PortfolioView>,
    cards: Vec<Card29>,
    /// Files without a picture (another kind, locked, damaged).
    plain: Vec<usize>,
    pub(crate) preview: Preview29,
    /// The column beside a previewed PDF.
    pub(crate) rail: Rail30,
    /// What the preview shall show.
    pending: Pending29,
    /// Files and boxes the last paint had room for.
    pub(crate) wanted: Vec<(usize, [f32; 4])>,
    pub(crate) scrolled: f32,
    pub(crate) frame: [f32; 4],
    /// Pictures no longer needed.
    freed: Vec<usize>,
    /// The next web page or clipboard picture goes into the portfolio.
    pub(crate) web: bool,
    clip: bool,
}

impl Folio29 {
    pub(crate) fn card(&mut self, file: usize) -> Option<&mut Card29> {
        self.cards.iter_mut().find(|c| c.file == file)
    }

    /// The preview shall show `e`.
    pub(crate) fn show(&mut self, e: Option<Entry29>) {
        self.pending = Pending29::Show(e);
    }

    pub(crate) fn scroll(&mut self, dy: f32) {
        self.scrolled += dy * 0.8;
        if let Preview29::Doc(d) = &mut self.preview {
            d.view.scroll_by(0.0, dy * 0.8);
        }
    }

    fn free(&mut self, c: &Card29) {
        self.freed
            .extend(c.view.stored_keys().iter().map(|k| c.base + k));
    }

    fn set_preview(&mut self, to: Preview29) {
        if let Preview29::Doc(d) = std::mem::replace(&mut self.preview, to) {
            self.free(&d);
        }
        self.scrolled = 0.0;
        self.rail.turn();
        self.rail.panel = [0.0; 4];
    }

    /// A line of the column's open panel was clicked.
    pub(crate) fn rail_row(&mut self, n: usize) {
        if let Preview29::Doc(d) = &mut self.preview {
            self.rail.press(n, &mut d.view);
        }
    }

    /// The files changed: nothing known of them holds.
    pub(crate) fn forget(&mut self) {
        for c in std::mem::take(&mut self.cards) {
            self.free(&c);
        }
        self.plain.clear();
        self.wanted.clear();
        self.set_preview(Preview29::Nothing);
    }
}

/// The tab's commands.
pub(crate) fn folio_items29() -> Vec<(&'static str, Kind)> {
    use Kind::{Big, Sep};
    let big = |id, icon, key, menu| (id, Big(icon, key, menu));
    vec![
        big(
            "folio29.layout",
            "folioLayout29",
            "pdfRound29.fLayout",
            false,
        ),
        big(
            "folio29.details",
            "folioDetails29",
            "pdfRound29.fDetails",
            false,
        ),
        big("folio29.cover", "folioCover29", "pdfRound29.fCover", false),
        big("folio29.pane", "folioPane29", "pdfRound29.fPane", true),
        big("folio29.start", "folioStart29", "pdfRound29.fStart", true),
        ("folio29.sep1", Sep),
        big("folio29.files", "folioFiles29", "pdfRound29.fFiles", false),
        big(
            "folio29.folder",
            "folioAddFolder29",
            "pdfRound29.fFolder",
            false,
        ),
        big("folio29.tabs", "folioTabs29", "pdfRound29.fTabs", false),
        big("folio29.web", "fromWeb", "pdfRound29.fWeb", false),
        big("folio29.clip", "fromClipboard", "pdfRound29.fClip", false),
        big("folio29.new", "folioNew29", "pdfRound29.fNew", false),
        ("folio29.sep2", Sep),
        big("folio29.toc", "folioToc29", "pdfRound29.fToc", false),
        ("folio29.sep3", Sep),
    ]
}

const TICKS: [&str; 12] = [
    "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "t10", "t11",
];

/// The lines of a text file, when it is one: UTF-8 or UTF-16, at most a megabyte of it.
fn text_lines(name: &str, bytes: &[u8]) -> Option<Vec<String>> {
    const KINDS: [&str; 10] = [
        "txt", "csv", "log", "md", "ini", "json", "xml", "tsv", "yaml", "yml",
    ];
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    if !KINDS.contains(&ext.as_str()) {
        return None;
    }
    let bytes = &bytes[..bytes.len().min(1 << 20)];
    let wide = |big: bool| {
        let pair = |c: &[u8]| {
            let c = [c[0], c[1]];
            if big {
                u16::from_be_bytes(c)
            } else {
                u16::from_le_bytes(c)
            }
        };
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(pair).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xFF, 0xFE, ..] => wide(false),
        [0xFE, 0xFF, ..] => wide(true),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let line = |l: &str| -> String {
        let l = l.trim_start_matches('\u{feff}').replace('\t', "    ");
        l.chars().filter(|c| !c.is_control()).take(400).collect()
    };
    Some(text.lines().map(line).collect())
}

impl EditorWindow {
    /// The portfolio of the document shown, and the Portfolio tab while there is one.
    pub(crate) fn sync_folio29(&mut self) {
        let key = self.r.key_base().filter(|_| self.showing_doc());
        if let Some(key) = key {
            let mine = |p: &PortfolioView| p.tab == key;
            if !self.five.portfolio.as_ref().is_some_and(mine) {
                let others = &mut self.folio29.others;
                others.extend(self.five.portfolio.take());
                let at = others.iter().position(mine);
                self.five.portfolio = at.map(|k| others.remove(k));
            }
        }
        if self.folio29.tab != key {
            self.folio29.forget();
            self.folio29.tab = key;
            let picked = self.five.portfolio.as_ref();
            self.folio29.pending = Pending29::Show(picked.and_then(PortfolioView::picked));
        }
        // The window's own column is the preview's while the lists show.
        let away = self.portfolio_shown();
        self.r.set_nav_away30(away, &Estimate);
        if self.comb9.is_some() {
            return;
        }
        let want = key.is_some() && self.five.portfolio.is_some();
        if want != self.r.has_tab29(TAB) {
            // A portfolio opens on its tab.
            self.r
                .set_context_tab9(&TABS, want.then_some(TAB), want, &Estimate);
        }
        if let (true, Some(v)) = (want, &self.five.portfolio) {
            self.r.on.insert(match (v.cover, v.tiles) {
                (true, _) => "folio29.cover",
                (_, true) => "folio29.layout",
                _ => "folio29.details",
            });
            for (id, _) in folio_items29() {
                let on = !v.cover
                    || matches!(
                        id,
                        "folio29.layout"
                            | "folio29.details"
                            | "folio29.cover"
                            | "folio29.start"
                            | "folio29.toc"
                    );
                self.r.enabled_override.insert(id, on);
            }
        }
    }

    /// Put the portfolio shown aside: another document comes in front.
    pub(crate) fn keep_folio29(&mut self) {
        let others = &mut self.folio29.others;
        others.extend(self.five.portfolio.take());
    }

    /// Pages of the File menu as commands (More Commands of the Quick Access and the ribbon);
    /// false when `cmd` is another one.
    pub(crate) fn file29_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "bs.create" | "bs.optimizer" | "bs.actionWizard" | "bs.export" | "bs.index"
            | "bs.share" | "bs.skins" => {
                self.open_backstage();
                self.backstage_command(cmd);
            }
            "bs.batch" | "bs.revert" => self.backstage_command(cmd),
            _ => return false,
        }
        true
    }

    /// Commands of the tab; false when `cmd` is another one.
    pub(crate) fn folio29_command(&mut self, cmd: &str) -> bool {
        let Some(what) = cmd.strip_prefix("folio29.") else {
            return false;
        };
        let Some(v) = self.five.portfolio.as_mut() else {
            return true;
        };
        match what {
            "layout" | "details" => {
                v.cover = false;
                v.tiles = what == "layout";
                v.scroll = 0.0;
                v.share = None;
            }
            "cover" => v.cover = true,
            "pane" | "start" => self.folio_menu29(what == "pane"),
            "pane.0" | "pane.1" | "pane.2" => {
                v.pane = Some(match what {
                    "pane.0" => Pane29::Right,
                    "pane.1" => Pane29::Bottom,
                    _ => Pane29::Off,
                });
                v.share = None;
            }
            "start.0" | "start.1" | "start.2" | "start.3" => {
                let to = match what {
                    "start.1" => Some(FolioView::Layout),
                    "start.2" => Some(FolioView::Details),
                    "start.3" => Some(FolioView::Cover),
                    _ => None,
                };
                let first = v.first;
                v.start = to;
                let to = to.or(first).unwrap_or(FolioView::Details);
                let r = self.doc_edit(|d| {
                    if d.folio_view() == Some(to) {
                        Ok(())
                    } else {
                        d.set_folio_view(to)
                    }
                });
                self.folio_done29(r);
            }
            "files" => self.portfolio_edit28(true),
            "folder" => self.push(ReaderRequest::PickFile {
                purpose: "folio29dir.dirpath".into(),
                filters: Vec::new(),
            }),
            "tabs" => self.folio_tabs29(),
            "web" => {
                self.m26.web_insert = false;
                self.open_web18("");
                self.folio29.web = true;
            }
            "clip" => {
                self.folio29.clip = true;
                self.push(ReaderRequest::Command("host.clipboardImage".into()));
            }
            "new" => {
                let c = vec![
                    label(21.0, 66.0, self.t("pdfRound29.folderName")),
                    edit("name", [21.0, 82.0, 503.0, 33.0], On::Always),
                    button(
                        "ok",
                        [255.0, 135.0, 123.0, 33.0],
                        self.t("pdfReader.ok"),
                        On::Always,
                    ),
                    button(
                        "cancel",
                        [401.0, 135.0, 123.0, 33.0],
                        self.t("pdfReader.cancel"),
                        On::Always,
                    ),
                ];
                let mut f = Form::new(self.t("pdfRound29.newFolder"), (545.0, 190.0), c);
                f.focus = Some(1);
                self.form8.push((f, FormWhat::D29(Dlg29::FolioNew)));
            }
            "toc" => {
                let text = self.t("pdfRound29.tocAsk");
                self.ask29(Dlg29::FolioToc, "pdfRound29.tocTitle", &text);
            }
            _ => {}
        }
        true
    }

    fn folio_menu29(&mut self, pane: bool) {
        let id = if pane {
            "folio29.pane"
        } else {
            "folio29.start"
        };
        let (Some(r), Some(v)) = (self.r.control_rect(id), self.five.portfolio.as_ref()) else {
            return;
        };
        let (keys, on): (&[&str], usize) = if pane {
            let on = v.pane() as usize;
            let keys = &[
                "pdfRound29.paneRight",
                "pdfRound29.paneBottom",
                "pdfRound29.paneOff",
            ];
            (keys, on)
        } else {
            let on = match v.start {
                None => 0,
                Some(FolioView::Layout) => 1,
                Some(FolioView::Details) => 2,
                Some(FolioView::Cover) => 3,
            };
            let keys = &[
                "pdfRound29.startKeep",
                "pdfRound29.startLayout",
                "pdfRound29.startDetails",
                "pdfRound29.startCover",
            ];
            (keys, on)
        };
        let items = keys
            .iter()
            .enumerate()
            .map(|(k, key)| crate::popup::MenuItem {
                label: self.t(key),
                choice: crate::popup::Choice::Command(format!("{id}.{k}")),
                checked: k == on,
                dim: false,
            })
            .collect();
        let menu = self.menu_open9(items, r);
        self.r.set_menu9(menu, id);
    }

    /// After a change of the portfolio: its message, or the lists as they are now.
    fn folio_done29(&mut self, r: Result<(), String>) {
        if let Err(e) = r {
            self.set_status(&e);
        }
        self.after_doc_edit();
    }

    /// The folder new files go into.
    pub(crate) fn folio_at29(&self) -> u32 {
        self.five.portfolio.as_ref().map_or(0, |p| p.folder)
    }

    /// Put `files` (name, bytes, date of change) into the folder shown.
    pub(crate) fn folio_put29(&mut self, files: &[(String, Vec<u8>, String)]) {
        let at = self.folio_at29();
        let r = self.doc_edit(|d| d.embed_in(files, at, &now28()));
        self.folio_done29(r);
    }

    fn folio_tabs29(&mut self) {
        let mine = self.r.active_tab();
        let tabs: Vec<(usize, String)> = (0..self.r.tab_count())
            .filter(|i| *i != mine)
            .filter_map(|i| Some((i, self.r.doc_tab_name(i)?.to_owned())))
            .take(TICKS.len())
            .collect();
        if tabs.is_empty() {
            let s = self.t("pdfRound29.noTabs");
            self.set_status(&s);
            return;
        }
        let mut c = vec![label(21.0, 66.0, self.t("pdfRound29.pickTabs"))];
        let mut y = 98.0;
        for (id, (_, name)) in TICKS.iter().zip(&tabs) {
            c.push(check(id, 30.0, y, name.clone()));
            y += 30.0;
        }
        for (id, key, x) in [
            ("ok", "pdfReader.ok", 255.0),
            ("cancel", "pdfReader.cancel", 401.0),
        ] {
            c.push(button(
                id,
                [x, y + 8.0, 123.0, 33.0],
                self.t(key),
                On::Always,
            ));
        }
        let mut f = Form::new(self.t("pdfRound29.addTabs"), (545.0, y + 63.0), c);
        for id in &TICKS[..tabs.len()] {
            f.set(id, Val::Pick(1));
        }
        self.form8.push((f, FormWhat::D29(Dlg29::FolioTabs)));
    }

    /// Information: name, size and dates of the chosen line, its description to change.
    pub(crate) fn folio_info29(&mut self) {
        let Some(v) = &self.five.portfolio else {
            return;
        };
        let (name, size, made, last, note) = match v.picked() {
            Some(Entry29::File(i)) => {
                let (Some(f), Some(m)) = (v.files.get(i), v.more.get(i)) else {
                    return;
                };
                (
                    f.name.clone(),
                    size_label(f.size),
                    m.created.clone(),
                    f.modified.clone(),
                    f.description.clone(),
                )
            }
            Some(Entry29::Folder(id)) => {
                let Some(f) = v.folders.iter().find(|f| f.id == id) else {
                    return;
                };
                (
                    f.name.clone(),
                    String::new(),
                    f.created.clone(),
                    f.modified.clone(),
                    f.description.clone(),
                )
            }
            None => return,
        };
        let mut c = Vec::new();
        let mut y = 72.0;
        for (key, text) in [
            ("pdfRound29.infoName", name),
            ("pdfRound29.infoSize", size),
            ("pdfRound29.infoCreated", made),
            ("pdfRound29.infoModified", last),
        ] {
            c.push(label(24.0, y, self.t(key)));
            c.push(label(150.0, y, text));
            y += 38.0;
        }
        c.push(label(24.0, y, self.t("pdfRound29.infoNote")));
        c.push(Ctl::Edit {
            id: "note",
            r: [150.0, y - 14.0, 377.0, 180.0],
            multi: true,
            on: On::Always,
        });
        for (id, key, x) in [
            ("ok", "pdfReader.ok", 261.0),
            ("cancel", "pdfReader.cancel", 404.0),
        ] {
            c.push(button(id, [x, 430.0, 123.0, 33.0], self.t(key), On::Always));
        }
        let f = Form::new(self.t("pdfRound29.infoTitle"), (551.0, 484.0), c)
            .with("note", Val::Text(note));
        self.form8.push((f, FormWhat::D29(Dlg29::FolioInfo)));
    }

    /// OK of the tab's dialogs.
    pub(crate) fn folio_ok29(&mut self, what: Dlg29, f: &Form) {
        match what {
            Dlg29::FolioNew => {
                let name = f.text("name").trim().to_owned();
                if name.is_empty() {
                    return;
                }
                let at = self.folio_at29();
                let r = self.doc_edit(|d| d.add_folio_folder(at, &name, &now28()));
                self.folio_done29(r.map(|_| ()));
            }
            Dlg29::FolioInfo => {
                let note = f.text("note").trim_end().to_owned();
                let picked = self.five.portfolio.as_ref().and_then(PortfolioView::picked);
                let r = self.doc_edit(|d| match picked {
                    Some(Entry29::File(i)) => d.describe_embedded_file(i, &note),
                    Some(Entry29::Folder(id)) => d.describe_folio_folder(id, &note),
                    None => Ok(()),
                });
                self.folio_done29(r);
            }
            Dlg29::FolioTabs => {
                let mine = self.r.active_tab();
                let tabs = (0..self.r.tab_count()).filter(|i| *i != mine);
                let ticked: Vec<usize> = tabs
                    .zip(TICKS)
                    .filter(|(_, id)| f.pick(id) == 1)
                    .map(|t| t.0)
                    .collect();
                let mut files = Vec::new();
                for i in ticked {
                    let name = self.r.doc_tab_name(i).unwrap_or_default().to_owned();
                    let pdf = name.to_ascii_lowercase().ends_with(".pdf");
                    let name = if pdf { name } else { format!("{name}.pdf") };
                    match self.r.tab_view_mut(i).map(|v| v.doc().snapshot()) {
                        Some(Ok(b)) => files.push((name, b, now28())),
                        Some(Err(e)) => self.set_status(&format!("{name}: {e}")),
                        None => {}
                    }
                }
                if !files.is_empty() {
                    self.folio_put29(&files);
                }
            }
            Dlg29::FolioToc => {
                let title = self.t("pdfRound29.tocPage");
                let mut lines = Vec::new();
                if let Some(v) = &self.five.portfolio {
                    contents(v, 0, 0, &mut lines);
                }
                let r = self.doc_edit(|d| d.write_folio_contents(&title, &lines));
                let done = r.is_ok();
                self.folio_done29(r);
                if let (true, Some(v)) = (done, self.five.portfolio.as_mut()) {
                    v.cover = true;
                    if let Some(v) = self.r.view_mut() {
                        v.go_to(1, None);
                    }
                }
            }
            _ => {}
        }
    }

    /// Take the chosen folder out, or else the chosen file.
    pub(crate) fn folio_remove29(&mut self) {
        let picked = self.five.portfolio.as_ref().and_then(PortfolioView::picked);
        let r = match picked {
            Some(Entry29::File(i)) => self.doc_edit(|d| d.remove_embedded_file(i)),
            Some(Entry29::Folder(id)) => self.doc_edit(|d| d.remove_folio_folder(id)),
            None => return,
        };
        self.folio_done29(r);
    }

    /// A folder picked for Add Folder; false for other purposes.
    pub(crate) fn folio29_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != "folio29dir" {
            return false;
        }
        let at = self.folio_at29();
        let mut room = MOST;
        let mut missed = 0;
        let r = self.doc_edit(|d| {
            d.begin_group("add folder");
            let r = put_folder(d, path, at, DEEP, &mut room, &mut missed);
            d.end_group();
            r
        });
        self.folio_done29(r);
        if room == 0 || missed > 0 {
            let s = self.t("pdfRound29.notAll");
            self.set_status(&s);
        }
        true
    }

    /// The clipboard's picture for the portfolio; false when it is for something else.
    pub(crate) fn folio29_bytes(&mut self, purpose: &str, bytes: &[u8]) -> bool {
        if purpose != "clipboardImage" || !std::mem::take(&mut self.folio29.clip) {
            return false;
        }
        let png = bo_raster::codecs::decode_dib(bytes).and_then(bo_raster::rgba_to_png);
        if let Some(pdf) = png.and_then(|p| crate::editor_more::picture_pdf(&p).ok()) {
            let name = format!("{}.pdf", self.t("pdfRound29.clipName"));
            self.folio_put29(&[(name, pdf, now28())]);
        } else {
            let s = self.t("pdfEditor9.notPdf");
            self.set_status(&s);
        }
        true
    }

    /// The clipboard's picture was asked for by another command.
    pub(crate) fn folio_clip_off29(&mut self) {
        self.folio29.clip = false;
    }

    /// Bring the pictures of the views up to date; true when more work remains.
    pub(crate) fn prepare_folio29(&mut self, store: &mut dyn PdfStore) -> bool {
        let mut s = std::mem::take(&mut self.folio29);
        for k in s.freed.drain(..) {
            store.remove(k);
        }
        let mut more = false;
        if self.portfolio_shown() {
            let scale = self.ui_scale();
            if let Pending29::Show(e) = std::mem::take(&mut s.pending) {
                let to = self.preview_of29(e);
                s.set_preview(to);
            }
            // One file at a time, those in sight only.
            let wanted = std::mem::take(&mut s.wanted);
            let known =
                |s: &Folio29, i: usize| s.plain.contains(&i) || s.cards.iter().any(|c| c.file == i);
            if let Some(&(i, _)) = wanted.iter().find(|w| !known(&s, w.0)) {
                if s.cards.len() >= CARDS {
                    let gone = |c: &Card29| !wanted.iter().any(|w| w.0 == c.file);
                    if let Some(k) = s.cards.iter().position(gone) {
                        let c = s.cards.remove(k);
                        s.free(&c);
                    }
                }
                match self.card_of29(i) {
                    Some(mut c) => {
                        c.view.set_layout(Layout::Single);
                        c.view.set_fit(Fit::Page);
                        c.view.set_gap(1.0);
                        s.cards.push(c);
                    }
                    None => s.plain.push(i),
                }
                more = true;
            }
            for c in &mut s.cards {
                if let Some(&(_, r)) = wanted.iter().find(|w| w.0 == c.file) {
                    c.view.set_frame(r, scale);
                    more |= prepare_view29(&mut c.view, c.base, store, 4);
                }
            }
            s.wanted = wanted;
            if let Preview29::Doc(d) = &mut s.preview {
                if s.rail.stale {
                    let signs = |b: bo_pdfread::Parts| {
                        let rows = self.r.check25(b);
                        rows.into_iter().map(|r| (r.title, r.detail)).collect()
                    };
                    s.rail.fill(&d.view, &signs, &|k| self.t(k));
                }
                if s.frame[2] > 0.0 {
                    d.view.set_frame(s.frame, scale);
                    s.rail.want(&mut d.view, scale / 1.25);
                    more |= prepare_view29(&mut d.view, d.base, store, 24);
                }
            }
        }
        self.folio29 = s;
        more
    }

    /// Embedded file `i` as a document to draw, when it is a PDF anybody may read.
    fn card_of29(&mut self, i: usize) -> Option<Card29> {
        let f = self.five.portfolio.as_ref()?.files.get(i)?;
        if !f.name.to_ascii_lowercase().ends_with(".pdf") || f.size > LARGE {
            return None;
        }
        let bytes = self.with_doc(|d| d.embedded_file_bytes(i)).ok()?;
        self.card_from29(i, bytes)
    }

    fn card_from29(&mut self, file: usize, bytes: Vec<u8>) -> Option<Card29> {
        if PdfDocument::needs_password(&bytes) {
            return None;
        }
        let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).ok()?;
        Some(Card29 {
            file,
            view: ReaderView::new(doc),
            base: self.r.new_key29(),
        })
    }

    fn preview_of29(&mut self, e: Option<Entry29>) -> Preview29 {
        let i = match e {
            None => return Preview29::Nothing,
            Some(Entry29::Folder(_)) => return Preview29::Unknown,
            Some(Entry29::File(i)) => i,
        };
        let p = self.five.portfolio.as_ref();
        let name = p.and_then(|p| p.files.get(i)).map(|f| f.name.clone());
        let bytes = self.with_doc(|d| d.embedded_file_bytes(i));
        let (Some(name), Ok(bytes)) = (name, bytes) else {
            return Preview29::Unknown;
        };
        if let Some(lines) = text_lines(&name, &bytes) {
            return Preview29::Text(lines);
        }
        let bytes = if bytes.starts_with(b"%PDF") {
            bytes
        } else {
            match crate::editor_more::picture_pdf(&bytes) {
                Ok(b) => b,
                Err(_) => return Preview29::Unknown,
            }
        };
        if PdfDocument::needs_password(&bytes) {
            return Preview29::Locked;
        }
        match self.card_from29(i, bytes) {
            Some(mut c) => {
                c.view.set_layout(Layout::Continuous);
                c.view.set_fit(Fit::Width);
                Preview29::Doc(Box::new(c))
            }
            None => Preview29::Unknown,
        }
    }
}

/// The table of contents: the files of each folder, then its folders.
fn contents(v: &PortfolioView, folder: u32, depth: usize, out: &mut Vec<ContentsLine>) {
    if depth > 32 {
        return;
    }
    let files = v.files.iter().zip(&v.more).filter(|f| f.1.folder == folder);
    out.extend(files.map(|(f, _)| ContentsLine {
        depth,
        text: f.name.clone(),
        folder: false,
    }));
    for f in v.folders.iter().filter(|f| f.parent == folder) {
        out.push(ContentsLine {
            depth,
            text: f.name.clone(),
            folder: true,
        });
        contents(v, f.id, depth + 1, out);
    }
}

/// Put disk folder `path` with everything in it into folder `at`. Links are not followed.
fn put_folder(
    d: &mut PdfDocument,
    path: &Path,
    at: u32,
    deep: usize,
    room: &mut usize,
    missed: &mut usize,
) -> Result<(), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let here = d.add_folio_folder(at, &name, &now28())?;
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for e in entries {
        if *room == 0 {
            break;
        }
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            *room -= 1;
            folders.push(e.path());
        } else if kind.is_file() {
            *room -= 1;
            match std::fs::read(e.path()) {
                Ok(b) => {
                    let name = e.file_name().to_string_lossy().into_owned();
                    files.push((name, b, changed(&e.path()).1));
                }
                Err(_) => *missed += 1,
            }
        }
    }
    if !files.is_empty() {
        d.embed_in(&files, here, &now28())?;
    }
    for f in folders {
        if deep == 0 {
            *missed += 1;
        } else {
            put_folder(d, &f, here, deep - 1, room, missed)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_are_read_as_text_only_by_their_kind() {
        assert_eq!(text_lines("a.bin", b"x"), None);
        assert_eq!(text_lines("none", b"x"), None);
        let lines = text_lines("a.TXT", "một\r\nhai\tba\n".as_bytes());
        assert_eq!(lines, Some(vec!["một".into(), "hai    ba".into()]));
        let wide = [0xFF, 0xFE, b'a', 0, b'b', 0];
        assert_eq!(text_lines("a.csv", &wide), Some(vec!["ab".into()]));
    }
}

#[cfg(test)]
#[path = "editor_folio29_tests.rs"]
mod views;
