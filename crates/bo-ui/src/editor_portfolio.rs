//! PDF portfolio views, as the reference editor shows a portfolio (measured at 125 %, round 29:
//! `docs/ui/REPORT-editor.md`): Layout is a column of cards with a band across, Details a list
//! with sortable columns; both have a path row, folders, and a preview at the right or below.
//! The cover sheet is the document's own page. The commands are in `editor_folio29`.
use crate::editor_folio29::{Folio29, Pane29, Preview29};
use crate::editor_form8::text_w;
use crate::editor_rail30::Look30;
use crate::editor_window::{inside, EditorWindow};
use crate::reader_icons::{self, Ink};
use crate::reader_window::{paint_view29, ReaderRequest};
use crate::{Font, Input, Key, Painter, TextStyle};
use bo_pdfread::{EmbeddedFile, FolioFile, FolioFolder};
use bo_render::{PathSeg, Rgba};

/// A line of a view: file by its place in the document's list, or folder by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry29 {
    File(usize),
    Folder(u32),
}

/// What a click hits beside the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hit29 {
    /// A folder of the path (0: Home).
    Path(u32),
    Open,
    Save,
    Info,
    Delete,
    /// A column's heading.
    Column(usize),
    /// The bar between the list and the preview.
    Bar,
    /// A panel of the preview's column, a line of the open one, the edge beside it.
    Rail(usize),
    RailRow(usize),
    RailEdge,
}

/// The views of the portfolio in the document whose pictures start at key `tab`.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // what is shown, each on its own
pub(crate) struct PortfolioView {
    pub tab: usize,
    pub files: Vec<EmbeddedFile>,
    pub more: Vec<FolioFile>,
    pub folders: Vec<FolioFolder>,
    /// The chosen file; a folder chosen instead is in `chosen`.
    pub selected: Option<usize>,
    pub chosen: Option<u32>,
    /// Rectangles of `lines` from the last paint (window pixels).
    pub rows: Vec<[f32; 4]>,
    pub lines: Vec<Entry29>,
    pub hits: Vec<([f32; 4], Hit29)>,
    /// Showing the cover page instead of the list.
    pub cover: bool,
    /// The Layout view instead of Details.
    pub tiles: bool,
    /// The folder shown (0: the top).
    pub folder: u32,
    /// Where the preview is; `None`: at the right of the cards, below the list.
    pub pane: Option<Pane29>,
    /// Column the list is sorted by, and whether from its end.
    pub sort: Option<(usize, bool)>,
    /// List pixels scrolled, and how far it goes.
    pub scroll: f32,
    pub reach: f32,
    /// Share of the area the list has.
    pub share: Option<f32>,
    pub dragging: bool,
    /// The list's and the preview's rectangles.
    pub list: [f32; 4],
    pub preview: [f32; 4],
    /// How the document said it opens, and what the user chose instead (Default View).
    pub first: Option<bo_pdfread::FolioView>,
    pub start: Option<bo_pdfread::FolioView>,
}

const TEXT: Rgba = Rgba(34, 34, 34, 255);
const BACK: Rgba = Rgba(171, 171, 171, 255);
const PATH_BG: Rgba = Rgba(250, 250, 252, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const RULE: Rgba = Rgba(160, 163, 172, 255);
const BAR: Rgba = Rgba(222, 222, 222, 255);
const ROW: Rgba = Rgba(249, 250, 253, 255);

/// "31 Bytes" / "98.91 KB" / "8.647 KB" as the reference writes sizes: four figures.
pub(crate) fn size_label(n: usize) -> String {
    if n < 1024 {
        return format!("{n} Bytes");
    }
    #[allow(clippy::cast_precision_loss)]
    let kb = n as f64 / 1024.0;
    let (v, unit) = if kb < 1024.0 {
        (kb, "KB")
    } else {
        (kb / 1024.0, "MB")
    };
    let places = if v < 10.0 {
        3
    } else if v < 100.0 {
        2
    } else {
        1
    };
    format!("{v:.places$} {unit}")
}

/// Headings of the Details view and the least width of each column.
const COLUMNS: [(&str, f32); 7] = [
    ("pdfEditor.colName", 103.0),
    ("pdfEditor.colDescription", 148.0),
    ("pdfRound29.colCreated", 122.0),
    ("pdfEditor.colModified", 125.0),
    ("pdfEditor.colSize", 90.0),
    ("pdfRound29.colPacked", 193.0),
    ("pdfRound29.colOrder", 90.0),
];

impl PortfolioView {
    pub(crate) fn pane(&self) -> Pane29 {
        self.pane.unwrap_or(if self.tiles {
            Pane29::Right
        } else {
            Pane29::Bottom
        })
    }

    /// Files and folders in folder `id`, folders under it included in the count.
    fn count(&self, id: u32) -> usize {
        let files = self.more.iter().filter(|m| m.folder == id).count();
        files + self.folders.iter().filter(|f| f.parent == id).count()
    }

    /// The lines of the folder shown, in the order they have.
    pub(crate) fn entries(&self) -> Vec<Entry29> {
        let at = |i: usize| self.more.get(i).map_or(0, |m| m.folder);
        let files = (0..self.files.len()).filter(|i| at(*i) == self.folder);
        let mut out: Vec<Entry29> = files.map(Entry29::File).collect();
        let folders = self.folders.iter().filter(|f| f.parent == self.folder);
        out.extend(folders.map(|f| Entry29::Folder(f.id)));
        if let Some((column, back)) = self.sort {
            let mut keyed: Vec<_> = out
                .iter()
                .enumerate()
                .map(|(order, e)| (self.sort_key(*e, column, order), *e))
                .collect();
            keyed.sort_by(|a, b| a.0.cmp(&b.0));
            if back {
                keyed.reverse();
            }
            out = keyed.into_iter().map(|k| k.1).collect();
        }
        out
    }

    fn sort_key(&self, e: Entry29, column: usize, order: usize) -> (usize, String) {
        let cells = self.cells(e, order);
        let number = match (e, column) {
            (Entry29::File(i), 4) => self.files.get(i).map_or(0, |f| f.size),
            (Entry29::File(i), 5) => self.more.get(i).map_or(0, |f| f.packed),
            (_, 6) => order,
            _ => 0,
        };
        if matches!(column, 4..=6) {
            (number, String::new())
        } else {
            (0, cells[column.min(3)].to_lowercase())
        }
    }

    /// The columns' texts of a line.
    fn cells(&self, e: Entry29, order: usize) -> [String; 7] {
        let order = order.to_string();
        match e {
            Entry29::File(i) => {
                let (f, m) = (self.files.get(i), self.more.get(i));
                [
                    f.map_or_else(String::new, |f| f.name.clone()),
                    f.map_or_else(String::new, |f| f.description.clone()),
                    m.map_or_else(String::new, |m| m.created.clone()),
                    f.map_or_else(String::new, |f| f.modified.clone()),
                    f.map_or_else(String::new, |f| size_label(f.size)),
                    m.map_or_else(String::new, |m| size_label(m.packed)),
                    order,
                ]
            }
            Entry29::Folder(id) => {
                let f = self.folders.iter().find(|f| f.id == id);
                let name = f.map_or("", |f| f.name.as_str());
                [
                    format!("{name} ({})", self.count(id)),
                    f.map_or_else(String::new, |f| f.description.clone()),
                    f.map_or_else(String::new, |f| f.created.clone()),
                    f.map_or_else(String::new, |f| f.modified.clone()),
                    String::new(),
                    String::new(),
                    order,
                ]
            }
        }
    }

    /// The folders from the top to the one shown.
    fn path(&self) -> Vec<&FolioFolder> {
        let mut out = Vec::new();
        let mut at = self.folder;
        while let Some(f) = self.folders.iter().find(|f| f.id == at) {
            out.insert(0, f);
            if out.len() > 64 {
                break;
            }
            at = f.parent;
        }
        out
    }

    pub(crate) fn picked(&self) -> Option<Entry29> {
        let folder = self.chosen.map(Entry29::Folder);
        folder.or(self.selected.map(Entry29::File))
    }

    /// Show folder `id`.
    pub(crate) fn enter(&mut self, id: u32) {
        self.folder = id;
        self.selected = None;
        self.chosen = None;
        self.scroll = 0.0;
        self.first30();
    }

    /// Choose the first line, as the reference does.
    pub(crate) fn first30(&mut self) {
        match self.entries().first() {
            Some(Entry29::File(i)) => self.selected = Some(*i),
            Some(Entry29::Folder(id)) => self.chosen = Some(*id),
            None => {}
        }
    }

    /// Bring line `k` into the list's frame.
    fn reveal(&mut self, k: usize) {
        if let Some(r) = self.rows.get(k) {
            let (top, end) = (self.list[1], self.list[1] + self.list[3]);
            if r[1] < top {
                self.scroll -= top - r[1];
            } else if r[1] + r[3] > end {
                self.scroll += r[1] + r[3] - end;
            }
            self.scroll = self.scroll.clamp(0.0, self.reach);
        }
    }
}

impl EditorWindow {
    /// A document was opened: a portfolio shows the view it asks for, else Details.
    pub(crate) fn portfolio_opened(&mut self) {
        let Some(tab) = self.r.key_base() else {
            self.five.portfolio = None;
            return;
        };
        let view = self
            .with_doc(|d| {
                Ok(d.is_portfolio().then(|| PortfolioView {
                    tab,
                    files: d.embedded_files(),
                    more: d.folio_files(),
                    folders: d.folio_folders(),
                    first: d.folio_view(),
                    ..PortfolioView::default()
                }))
            })
            .unwrap_or_default();
        self.five.portfolio = view.map(|mut v| {
            v.tiles = v.first == Some(bo_pdfread::FolioView::Layout);
            v.cover = v.first == Some(bo_pdfread::FolioView::Cover);
            v.first30();
            v
        });
    }

    /// One of the lists is showing.
    pub(crate) fn portfolio_shown(&self) -> bool {
        self.five.portfolio.as_ref().is_some_and(|p| {
            !p.cover
                && Some(p.tab) == self.r.key_base()
                && self.showing_doc()
                && !self.organize_on()
        })
    }

    /// Convert › PDF Portfolio on a portfolio: switch between the list and the cover page.
    pub(crate) fn portfolio_toggle(&mut self) -> bool {
        let tab = self.r.key_base();
        match self.five.portfolio.as_mut() {
            Some(p) if Some(p.tab) == tab => {
                p.cover = !p.cover;
                true
            }
            _ => false,
        }
    }

    /// Open a line: a folder is entered, a PDF opens in a new tab, another file is saved.
    fn portfolio_open(&mut self, e: Entry29) {
        match e {
            Entry29::Folder(id) => {
                if let Some(p) = self.five.portfolio.as_mut() {
                    p.enter(id);
                    let e = p.picked();
                    self.folio29.show(e);
                }
            }
            Entry29::File(i) => self.portfolio_take(i, true),
        }
    }

    /// Open (a PDF, when `open`) or save embedded file `i`.
    fn portfolio_take(&mut self, i: usize, open: bool) {
        let p = self.five.portfolio.as_ref();
        let Some(name) = p.and_then(|p| p.files.get(i)).map(|f| f.name.clone()) else {
            return;
        };
        match self.with_doc(|d| d.embedded_file_bytes(i)) {
            Ok(bytes) if open && bytes.starts_with(b"%PDF") => {
                self.push(ReaderRequest::OpenPart { name, bytes });
            }
            Ok(bytes) => self.push(ReaderRequest::SaveBytes { name, bytes }),
            Err(e) => self.r.set_status(&e),
        }
    }

    fn portfolio_pick(&mut self, e: Option<Entry29>) {
        if let Some(p) = self.five.portfolio.as_mut() {
            p.selected = None;
            p.chosen = None;
            match e {
                Some(Entry29::File(i)) => p.selected = Some(i),
                Some(Entry29::Folder(id)) => p.chosen = Some(id),
                None => {}
            }
        }
        self.folio29.show(e);
    }

    fn portfolio_hit(&mut self, hit: Hit29) {
        let Some(p) = self.five.portfolio.as_mut() else {
            return;
        };
        let picked = p.picked();
        match hit {
            Hit29::Path(id) => {
                p.enter(id);
                let e = p.picked();
                self.folio29.show(e);
            }
            Hit29::Rail(k) => self.folio29.rail.toggle(k),
            Hit29::RailRow(n) => self.folio29.rail_row(n),
            Hit29::RailEdge => {
                let k = self.folio29.rail.open.unwrap_or(0);
                self.folio29.rail.toggle(k);
            }
            Hit29::Column(k) => {
                p.sort = match p.sort {
                    Some((c, false)) if c == k => Some((k, true)),
                    _ => Some((k, false)),
                };
            }
            Hit29::Bar => p.dragging = true,
            Hit29::Open => {
                if let Some(e) = picked {
                    self.portfolio_open(e);
                }
            }
            Hit29::Save => {
                if let Some(Entry29::File(i)) = picked {
                    self.portfolio_take(i, false);
                }
            }
            Hit29::Info => self.folio_info29(),
            Hit29::Delete => self.portfolio_edit28(false),
        }
    }

    /// Input over the lists; true when used.
    pub(crate) fn portfolio_input(&mut self, input: &Input) -> bool {
        // The File page, dialogs and the Find boxes come before the list.
        if self.bs.open || self.dialog_open() || !self.portfolio_shown() {
            return false;
        }
        if matches!(input, Input::Key(..)) && self.r.typing_target16().is_some() {
            return false;
        }
        // So do an open menu and the list of the command search, which lie over it.
        if self.r.open_menu_id().is_some() || self.tools.search_on {
            return false;
        }
        let area = self.doc_area();
        match *input {
            Input::Press { x, y, count, .. } if inside(area, x, y) => {
                let Some(p) = self.five.portfolio.as_ref() else {
                    return false;
                };
                if let Some(h) = p.hits.iter().find(|h| inside(h.0, x, y)) {
                    let h = h.1;
                    self.portfolio_hit(h);
                    return true;
                }
                if !inside(p.list, x, y) {
                    return true;
                }
                let k = p.rows.iter().position(|r| inside(*r, x, y));
                let e = k.and_then(|k| p.lines.get(k)).copied();
                if e != p.picked() || e.is_none() {
                    self.portfolio_pick(e);
                }
                if let (Some(e), true) = (e, count >= 2) {
                    self.portfolio_open(e);
                }
                true
            }
            Input::Drag { x, y } | Input::Move { x, y } => {
                let Some(p) = self.five.portfolio.as_mut().filter(|p| p.dragging) else {
                    return false;
                };
                let (at, whole) = if p.pane() == Pane29::Right {
                    (x - area[0], area[2])
                } else {
                    (y - area[1], area[3])
                };
                p.share = Some((at / whole.max(1.0)).clamp(0.12, 0.88));
                true
            }
            Input::Release { .. } => {
                let p = self.five.portfolio.as_mut();
                p.is_some_and(|p| std::mem::take(&mut p.dragging))
            }
            Input::Key(Key::Delete, _) => {
                self.portfolio_edit28(false);
                true
            }
            Input::Key(Key::Enter, _) => {
                let e = self.five.portfolio.as_ref().and_then(PortfolioView::picked);
                if let Some(e) = e {
                    self.portfolio_open(e);
                }
                true
            }
            Input::Key(Key::Backspace, _) => {
                if let Some(p) = self.five.portfolio.as_mut() {
                    let at = p.folder;
                    let up = p.folders.iter().find(|f| f.id == at).map(|f| f.parent);
                    if let Some(up) = up {
                        p.enter(up);
                        self.portfolio_pick(Some(Entry29::Folder(at)));
                    }
                }
                true
            }
            Input::Key(k @ (Key::Up | Key::Down), _) => {
                let mut to = None;
                if let Some(p) = self.five.portfolio.as_mut() {
                    let lines = p.entries();
                    let cur = p.picked().and_then(|e| lines.iter().position(|l| *l == e));
                    let next = match cur {
                        None => 0,
                        Some(c) if k == Key::Up => c.saturating_sub(1),
                        Some(c) => (c + 1).min(lines.len().saturating_sub(1)),
                    };
                    to = lines.get(next).copied();
                    p.reveal(next);
                }
                if to.is_some() {
                    self.portfolio_pick(to);
                }
                true
            }
            Input::Wheel(dy) if inside(area, self.pointer().0, self.pointer().1) => {
                let (x, y) = self.pointer();
                if let Some(p) = self.five.portfolio.as_mut() {
                    if inside(self.folio29.rail.panel, x, y) {
                        self.folio29.rail.wheel(dy);
                    } else if inside(p.preview, x, y) {
                        self.folio29.scroll(dy);
                    } else {
                        p.scroll = (p.scroll + dy * 0.8).clamp(0.0, p.reach);
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Paint the list and the preview over the document area.
    pub(crate) fn paint_portfolio(&mut self, p: &mut dyn Painter) {
        if !self.portfolio_shown() {
            return;
        }
        let Some(mut v) = self.five.portfolio.take() else {
            return;
        };
        let mut state = std::mem::take(&mut self.folio29);
        let a = self.doc_area();
        let k = self.ui_scale() / 1.25;
        let q = |n: f32| (n * k).round();
        let pane = v.pane();
        let bar = q(11.0);
        v.hits.clear();
        let (mut list, mut preview) = (a, [0.0; 4]);
        match pane {
            Pane29::Off => {}
            Pane29::Right => {
                let w = v.share.map_or(q(307.0), |s| s * a[2]).round();
                list[2] = w.min(a[2] - bar);
                preview = [a[0] + w + bar, a[1], (a[2] - w - bar).max(0.0), a[3]];
                v.hits.push(([a[0] + w, a[1], bar, a[3]], Hit29::Bar));
            }
            Pane29::Bottom => {
                let h = (v.share.unwrap_or(0.5) * a[3]).round();
                list[3] = h.min(a[3] - bar);
                preview = [a[0], a[1] + h + bar, a[2], (a[3] - h - bar).max(0.0)];
                v.hits.push(([a[0], a[1] + h, a[2], bar], Hit29::Bar));
            }
        }
        p.fill_rect(a[0], a[1], a[2], a[3], BACK);
        if let Some((r, _)) = v.hits.first() {
            p.fill_rect(r[0], r[1], r[2], r[3], BAR);
            let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            #[allow(clippy::cast_precision_loss)]
            for i in 0..22 {
                let along = q(5.0) * ((i / 2) as f32 - 5.0);
                let across = q(4.0) * ((i % 2) as f32 - 0.5);
                let (x, y) = if pane == Pane29::Right {
                    (cx + across, cy + along)
                } else {
                    (cx + along, cy + across)
                };
                p.fill_rect(x.round() - 1.0, y.round() - 1.0, q(2.0), q(2.0), TEXT);
            }
        }
        self.paint_path29(p, &mut v, [list[0], list[1], list[2], q(40.0)]);
        list[1] += q(40.0);
        list[3] = (list[3] - q(40.0)).max(0.0);
        if v.tiles {
            self.paint_cards29(p, &mut v, &mut state, list);
        } else {
            self.paint_list29(p, &mut v, &mut state, list);
        }
        v.preview = preview;
        if pane != Pane29::Off {
            self.paint_preview29(p, &mut state, preview, &mut v.hits);
        }
        self.folio29 = state;
        self.five.portfolio = Some(v);
        // The status text and a menu of the ribbon stay over it.
        self.r.paint_open_menu(p);
    }

    fn style29(&self) -> TextStyle {
        TextStyle {
            size: 15.0 / 1.375 * self.ui_scale(),
            bold: false,
        }
    }

    /// The path row: "Home ▸ folder ▸" and what can be done with the chosen line.
    fn paint_path29(&self, p: &mut dyn Painter, v: &mut PortfolioView, r: [f32; 4]) {
        let k = self.ui_scale() / 1.25;
        let q = |n: f32| (n * k).round();
        let st = self.style29();
        p.fill_rect(r[0], r[1], r[2], r[3], PATH_BG);
        p.push_clip(r[0], r[1], r[2], r[3]);
        let ty = r[1] + ((r[3] - st.size * 1.33) / 2.0).round();
        let mut x = r[0] + q(15.0);
        let home = self.t("pdfRound29.home");
        let mut steps = vec![(0, home)];
        steps.extend(v.path().iter().map(|f| (f.id, f.name.clone())));
        for (id, name) in steps {
            let w = text_w(&name, st.size).round();
            p.text(&name, x, ty, st, TEXT);
            v.hits
                .push(([x - q(4.0), r[1], w + q(8.0), r[3]], Hit29::Path(id)));
            x += w + q(9.0);
            let (cy, a) = (r[1] + r[3] / 2.0, q(4.0));
            let mark = [
                PathSeg::M(x, cy - a),
                PathSeg::L(x + a, cy),
                PathSeg::L(x, cy + a),
                PathSeg::Z,
            ];
            p.path(&mark, Some(TEXT), None);
            x += q(16.0);
        }
        // Over the end of a long path.
        let picked = v.picked();
        let file = matches!(picked, Some(Entry29::File(_)));
        let any = picked.is_some();
        let first = if v.tiles && v.pane() == Pane29::Right {
            (x + q(16.0))
                .min(r[0] + r[2] - q(196.0))
                .max(x.min(r[0] + r[2] - q(196.0)))
        } else {
            r[0] + r[2] - q(205.0)
        };
        p.fill_rect(first - q(4.0), r[1], q(204.0), r[3], PATH_BG);
        for (i, (icon, hit, on)) in [
            ("folioOpen29", Hit29::Open, any),
            ("save", Hit29::Save, file),
            ("info", Hit29::Info, any),
            ("bmDelete26", Hit29::Delete, any),
        ]
        .into_iter()
        .enumerate()
        {
            #[allow(clippy::cast_precision_loss)]
            let bx = first + q(50.0) * i as f32;
            let dim = Rgba(175, 175, 175, 255);
            let ink = Ink {
                ink: if on { Rgba(82, 82, 92, 255) } else { dim },
                accent: if on { self.accent() } else { dim },
            };
            reader_icons::draw(p, icon, bx, r[1] + q(9.0), q(22.0), ink);
            if on {
                v.hits.push(([bx - q(8.0), r[1], q(38.0), r[3]], hit));
            }
        }
        p.pop_clip();
    }

    /// A picture for a line: the folder, the file's first page, or a sheet.
    fn paint_mark29(
        &self,
        p: &mut dyn Painter,
        state: &mut Folio29,
        v: &PortfolioView,
        e: Entry29,
        r: [f32; 4],
    ) {
        let grey = Rgba(120, 120, 126, 255);
        let icon = |p: &mut dyn Painter, name: &str, tint: Rgba, size: f32| {
            let (x, y) = (r[0] + (r[2] - size) / 2.0, r[1] + (r[3] - size) / 2.0);
            let ink = Ink {
                ink: tint,
                accent: tint,
            };
            reader_icons::draw(p, name, x.round(), y.round(), size.round(), ink);
        };
        let size = r[2].min(r[3]).min(48.0 * self.ui_scale());
        match e {
            Entry29::Folder(_) => {
                icon(p, "folioFolder29", Rgba(222, 170, 60, 255), size);
            }
            Entry29::File(i) => {
                if let Some(c) = state.card(i) {
                    c.view.set_frame(r, self.ui_scale());
                    paint_view29(p, &c.view, c.base);
                    return;
                }
                let name = v.files.get(i).map_or("", |f| f.name.as_str());
                let pdf = name.to_ascii_lowercase().ends_with(".pdf");
                icon(p, if pdf { "file" } else { "summary" }, grey, size);
            }
        }
    }

    fn paint_cards29(
        &self,
        p: &mut dyn Painter,
        v: &mut PortfolioView,
        state: &mut Folio29,
        r: [f32; 4],
    ) {
        let k = self.ui_scale() / 1.25;
        let q = |n: f32| (n * k).round();
        let st = self.style29();
        let accent = self.accent();
        v.list = r;
        v.lines = v.entries();
        v.rows.clear();
        let (left, gap) = (q(20.0), q(26.0));
        let whole = r[2] - q(20.0);
        let w = q(320.0).min(whole - left).max(q(80.0));
        let across = ((whole / (w + gap)).floor() as usize).max(1);
        let h = q(319.0);
        #[allow(clippy::cast_precision_loss)]
        let tall = v.lines.len().div_ceil(across) as f32 * (h + gap) + q(22.0);
        v.reach = (tall - r[3]).max(0.0);
        v.scroll = v.scroll.min(v.reach);
        state.wanted.clear();
        p.push_clip(r[0], r[1], r[2], r[3]);
        let picked = v.picked();
        for (n, e) in v.lines.clone().into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let (cx, cy) = (
                r[0] + left + (w + gap) * (n % across) as f32,
                (r[1] + q(22.0) + (h + gap) * (n / across) as f32 - v.scroll).round(),
            );
            v.rows.push([cx, cy, w, h]);
            if cy + h < r[1] || cy > r[1] + r[3] {
                continue;
            }
            let on = picked == Some(e);
            let edge = if on { accent } else { Rgba(232, 236, 248, 255) };
            p.fill_rect(cx, cy, w, h, edge);
            let b = q(8.0);
            let face = Rgba(217, 217, 217, 255);
            p.fill_rect(cx + b, cy + b, w - 2.0 * b, h - 2.0 * b, face);
            if on {
                let wash = Rgba(accent.0, accent.1, accent.2, 60);
                p.fill_rect(cx + b, cy + b, w - 2.0 * b, h - 2.0 * b, wash);
            }
            // The band, a little wider than the card.
            let band = [cx - q(10.0), cy + q(16.0), w + q(10.0), q(50.0)];
            p.fill_rect(band[0], band[1], band[2], band[3], accent);
            let name = v.cells(e, n)[0].clone();
            p.push_clip(band[0], band[1], band[2] - q(44.0), band[3]);
            let ty = band[1] + ((band[3] - st.size * 1.33) / 2.0).round();
            p.text(&name, band[0] + q(20.0), ty, st, WHITE);
            p.pop_clip();
            let small = [
                band[0] + band[2] - q(38.0),
                band[1] + q(12.0),
                q(26.0),
                q(26.0),
            ];
            let kind = match e {
                Entry29::Folder(_) => "folioFolder29",
                Entry29::File(_) if name.to_ascii_lowercase().ends_with(".pdf") => "file",
                Entry29::File(_) => "summary",
            };
            let ink = Ink {
                ink: WHITE,
                accent: WHITE,
            };
            reader_icons::draw(p, kind, small[0], small[1], small[2], ink);
            let picture = [
                cx + q(74.0),
                cy + q(74.0),
                (w - q(148.0)).max(q(20.0)),
                q(228.0),
            ];
            if let Entry29::File(i) = e {
                state.wanted.push((i, picture));
            }
            self.paint_mark29(p, state, v, e, picture);
        }
        paint_reach29(p, r, v.scroll, v.reach, q(5.0));
        p.pop_clip();
    }

    fn paint_list29(
        &self,
        p: &mut dyn Painter,
        v: &mut PortfolioView,
        state: &mut Folio29,
        r: [f32; 4],
    ) {
        let k = self.ui_scale() / 1.25;
        let q = |n: f32| (n * k).round();
        let st = self.style29();
        let accent = self.accent();
        let lines = v.entries();
        let order = |e: Entry29| {
            let plain = PortfolioView {
                sort: None,
                ..v.clone()
            };
            plain.entries().iter().position(|x| *x == e).unwrap_or(0)
        };
        let cells: Vec<[String; 7]> = lines.iter().map(|e| v.cells(*e, order(*e))).collect();
        // Columns as wide as their texts need, up to a limit.
        let mut widths = COLUMNS.map(|c| q(c.1));
        for (c, w) in widths.iter_mut().enumerate() {
            let head = text_w(&self.t(COLUMNS[c].0), st.size) + q(28.0);
            let most = if c == 2 || c == 3 { 0.0 } else { q(420.0) };
            let need = cells
                .iter()
                .map(|t| text_w(&t[c], st.size) + q(28.0))
                .fold(0.0, f32::max);
            *w = w.max(head).max(need.min(most)).round();
        }
        let hh = q(31.0);
        p.push_clip(r[0], r[1], r[2], r[3]);
        p.fill_rect(r[0], r[1], r[2], hh, accent);
        let ty = r[1] + ((hh - st.size * 1.33) / 2.0).round();
        let mut x = r[0] + q(103.0);
        let mut starts = [0.0; 7];
        for (c, w) in widths.iter().enumerate() {
            starts[c] = x;
            if c > 0 {
                p.fill_rect(x, r[1], 1.0, hh, WHITE);
            }
            p.text(&self.t(COLUMNS[c].0), x + q(15.0), ty, st, WHITE);
            let end = if c == 6 { r[0] + r[2] } else { x + w };
            v.hits
                .push(([x, r[1], (end - x).max(0.0), hh], Hit29::Column(c)));
            if v.sort.map_or(c == 6, |s| s.0 == c) {
                let back = v.sort.is_some_and(|s| s.1);
                let (mx, my) = (end - q(14.0), r[1] + hh / 2.0);
                let a = q(if back { -5.0 } else { 5.0 });
                let mark = [
                    PathSeg::M(mx - q(5.0), my + a / 2.0),
                    PathSeg::L(mx + q(5.0), my + a / 2.0),
                    PathSeg::L(mx, my - a / 2.0),
                    PathSeg::Z,
                ];
                p.path(&mark, Some(WHITE), None);
            }
            x += w;
        }
        p.pop_clip();
        let list = [r[0], r[1] + hh, r[2], (r[3] - hh).max(0.0)];
        let rh = q(47.0);
        #[allow(clippy::cast_precision_loss)]
        let tall = lines.len() as f32 * rh;
        v.reach = (tall - list[3]).max(0.0);
        v.scroll = v.scroll.min(v.reach);
        v.rows.clear();
        let unknown = self.t("pdfEditor.unknown");
        state.wanted.clear();
        p.push_clip(list[0], list[1], list[2], list[3]);
        let picked = v.picked();
        for (n, (e, cells)) in lines.iter().zip(&cells).enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = (list[1] + rh * n as f32 - v.scroll).round();
            let row = [list[0], y, list[2], rh];
            v.rows.push(row);
            if y + rh < list[1] || y > list[1] + list[3] {
                continue;
            }
            p.fill_rect(row[0], row[1], row[2], row[3], ROW);
            if picked == Some(*e) {
                let wash = Rgba(accent.0, accent.1, accent.2, 70);
                p.fill_rect(row[0], row[1], row[2], row[3], wash);
            }
            p.fill_rect(row[0], y + rh - q(2.0), row[2], q(2.0), RULE);
            let mark = [r[0] + q(31.0), y + q(2.0), q(40.0), q(40.0)];
            if let Entry29::File(i) = *e {
                state.wanted.push((i, mark));
            }
            self.paint_mark29(p, state, v, *e, mark);
            for (c, text) in cells.iter().enumerate() {
                let x = starts[c] + q(15.0);
                p.push_clip(starts[c], y, widths[c].max(q(20.0)) - q(4.0), rh);
                let line = |p: &mut dyn Painter, s: &str, yc: f32| {
                    p.text(s, x, (y + yc - st.size * 0.665).round(), st, TEXT);
                };
                match text.split_once(' ') {
                    // Date over time.
                    Some((day, time)) if c == 2 || c == 3 => {
                        line(p, day, q(13.0));
                        line(p, time, q(33.0));
                    }
                    _ if text.is_empty() && (c == 2 || c == 3) => line(p, &unknown, q(23.0)),
                    _ => line(p, text, q(23.0)),
                }
                p.pop_clip();
            }
        }
        v.list = list;
        v.lines = lines;
        paint_reach29(p, list, v.scroll, v.reach, q(5.0));
        p.pop_clip();
    }

    fn paint_preview29(
        &self,
        p: &mut dyn Painter,
        state: &mut Folio29,
        r: [f32; 4],
        hits: &mut Vec<([f32; 4], Hit29)>,
    ) {
        let k = self.ui_scale() / 1.25;
        let q = |n: f32| (n * k).round();
        let st = self.style29();
        p.fill_rect(r[0], r[1], r[2], r[3], WHITE);
        p.push_clip(r[0], r[1], r[2], r[3]);
        state.frame = r;
        let key = match &mut state.preview {
            Preview29::Doc(d) => {
                let look = Look30 {
                    k,
                    text: st,
                    accent: self.accent(),
                    t: &|key| self.t(key),
                };
                let r = state.rail.paint(p, d, r, &look, hits);
                state.frame = r;
                p.fill_rect(r[0], r[1], r[2], r[3], Rgba(224, 224, 224, 255));
                d.view.set_frame(r, self.ui_scale());
                paint_view29(p, &d.view, d.base);
                let ((_, y), (_, most)) = d.view.scroll_state();
                paint_reach29(p, r, y, most, q(5.0));
                ""
            }
            Preview29::Text(lines) => {
                let font = Font {
                    family: "Consolas",
                    size: st.size,
                    weight: 400,
                    italic: false,
                    underline: false,
                };
                let lh = (st.size * 1.4).round();
                #[allow(clippy::cast_precision_loss)]
                let tall = lines.len() as f32 * lh + q(20.0);
                let most = (tall - r[3]).max(0.0);
                state.scrolled = state.scrolled.clamp(0.0, most);
                let first = (state.scrolled / lh).floor();
                let mut y = r[1] + q(10.0) + first * lh - state.scrolled;
                for l in lines.iter().skip(first as usize) {
                    if y > r[1] + r[3] {
                        break;
                    }
                    p.text_font(l, r[0] + q(12.0), y.round(), &font, TEXT);
                    y += lh;
                }
                paint_reach29(p, r, state.scrolled, most, q(5.0));
                ""
            }
            Preview29::Nothing => "pdfRound29.previewPick",
            Preview29::Locked => "pdfEditor.passwordProtected",
            Preview29::Unknown => "pdfRound29.previewUnknown",
        };
        if !key.is_empty() {
            let text = self.t(key);
            let w = text_w(&text, st.size);
            p.text(
                &text,
                (r[0] + (r[2] - w) / 2.0).round(),
                (r[1] + r[3] / 2.0 - st.size).round(),
                st,
                TEXT,
            );
        }
        p.pop_clip();
    }
}

/// How far a list is scrolled: a thin bar at its right edge.
pub(crate) fn paint_reach29(p: &mut dyn Painter, r: [f32; 4], at: f32, most: f32, w: f32) {
    if most <= 0.0 || r[3] <= 0.0 {
        return;
    }
    let h = (r[3] * r[3] / (r[3] + most)).max(24.0).min(r[3]);
    let y = r[1] + (r[3] - h) * (at / most).clamp(0.0, 1.0);
    let ink = Rgba(130, 130, 134, 255);
    p.fill_rect(r[0] + r[2] - w - 3.0, y.round(), w, h.round(), ink);
}
