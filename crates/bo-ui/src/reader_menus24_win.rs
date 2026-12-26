//! BlueReader round 24 (a child of `reader_window`): the drop-down menus as the reference
//! reader has them (compared one by one at 125 %, `docs/ui/REPORT-reader.md` round 24): icons,
//! the same rows in the same order, cascades beside a row, and the commands behind the rows
//! that were missing: Fit Visible, Line Weights, the status bar's three states, showing and
//! hiding comments, exporting the selected comments or the highlighted text, reading volume,
//! forms into an existing sheet, e-mailing every open document, and the menu of a document tab.
use super::draw::DrawTool;
use super::view4::Split;
use super::{Fit, Kind, Panel, ReaderRequest, ReaderView, ReaderWindow};
use crate::popup::{Choice, Menu, MenuItem};
use crate::{Input, TextMeasure};
use bo_pdfread::{FieldKind, PdfDocument, RenderOptions, TextLayer};

/// One row: command, label key, icon, ticked, dimmed.
pub(crate) type Row24 = (&'static str, &'static str, Option<&'static str>, bool, bool);

/// Commands of rows that open a cascade.
pub(crate) const SUB24: &str = "sub24.";

/// Ribbon buttons with the same menu in BlueReader and BlueEditor.
const SHARED26: [&str; 7] = [
    "menu.zoom",
    "menu.fit",
    "menu.rotate",
    "menu.split",
    "menu.read",
    "menu.viewSetting",
    "menu.commentOptions",
];

/// Status bar: shown, shown while the pointer is at the window's bottom edge, hidden.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Bar24 {
    #[default]
    Show,
    Auto,
    Hide,
}

/// Round 24 state of the window.
#[derive(Default)]
pub(crate) struct M24 {
    /// View › Read is switched on (Activate Read).
    pub(crate) read_on: bool,
    pub(crate) bar: Bar24,
    /// The hidden status bar shows for now (Auto).
    peek: bool,
    /// Fit Visible was the last zoom command, with the zoom it gave.
    visible: Option<f32>,
    /// Reading volume 0–100.
    volume: Option<i32>,
    /// Documents (tab keys) still to close; stops at the first Cancel.
    closing: Vec<usize>,
    /// Forms read for Combine Forms to a Sheet.
    combine: Vec<Vec<(String, String)>>,
    /// The next clipboard picture becomes a stamp.
    pub(crate) clip_stamp: bool,
    /// Stamp palette, custom and favourite stamps (`reader_stamps24_win.rs`).
    pub(crate) stamps: super::stamps24::Stamps24,
}

/// A row of a CSV file (RFC 4180): quoted fields, doubled quotes.
fn csv_line(cells: &[String]) -> String {
    let quoted: Vec<String> = cells
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
        .collect();
    quoted.join(",") + "\r\n"
}

/// Rows of a CSV file (RFC 4180; `,` or `;` between fields, whichever the first line has more
/// of).
fn csv_rows(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.trim_start_matches('\u{feff}');
    let head = text.lines().next().unwrap_or_default();
    let sep = if head.matches(';').count() > head.matches(',').count() {
        ';'
    } else {
        ','
    };
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    (rows, sep)
}

/// Field names and values of a form, buttons left out, each name once.
fn form_values(doc: &PdfDocument) -> Vec<(String, String)> {
    let fields = doc.form_fields();
    let mut out: Vec<(String, String)> = Vec::new();
    for f in &fields {
        if f.kind == FieldKind::Button || out.iter().any(|o| o.0 == f.name) {
            continue;
        }
        let value = fields
            .iter()
            .filter(|g| g.name == f.name)
            .find_map(|g| match g.kind {
                FieldKind::CheckBox | FieldKind::Radio => g.checked.then(|| g.value.clone()),
                _ => Some(g.value.clone()),
            })
            .unwrap_or_default();
        out.push((f.name.clone(), value));
    }
    out
}

/// Forms as one table: a column per field name in the order they first appear.
fn forms_table(forms: &[Vec<(String, String)>]) -> String {
    let mut names: Vec<String> = Vec::new();
    for (n, _) in forms.iter().flatten() {
        if !names.contains(n) {
            names.push(n.clone());
        }
    }
    let mut out = String::from("\u{feff}") + &csv_line(&names);
    for f in forms {
        let row: Vec<String> = names
            .iter()
            .map(|n| {
                f.iter()
                    .find(|(k, _)| k == n)
                    .map_or_else(String::new, |(_, v)| v.clone())
            })
            .collect();
        out += &csv_line(&row);
    }
    out
}

/// `sheet` (CSV) with the form's values as one more row under the columns of the same names;
/// fields without a column get a new one at the end.
fn append_form(sheet: &str, form: &[(String, String)]) -> String {
    let (mut rows, sep) = csv_rows(sheet);
    if rows.is_empty() {
        rows.push(Vec::new());
    }
    for (n, _) in form {
        if !rows[0].contains(n) {
            rows[0].push(n.clone());
        }
    }
    let row = rows[0]
        .iter()
        .map(|n| {
            form.iter()
                .find(|(k, _)| k == n)
                .map_or_else(String::new, |(_, v)| v.clone())
        })
        .collect();
    rows.push(row);
    let wide = rows[0].len();
    let mut out = String::from("\u{feff}");
    for r in &mut rows {
        r.resize(wide.max(r.len()), String::new());
        let line = csv_line(r);
        out += &if sep == ';' {
            line.replace("\",\"", "\";\"")
        } else {
            line
        };
    }
    out
}

impl ReaderWindow {
    /// Protect › Sign & Certify, as the reference reader's four rows.
    fn sign_rows25(&mut self) -> Vec<Row24> {
        let (place, doc) = (self.dim25("sign.place"), self.dim25("sign.doc"));
        vec![
            ("sign.place", "pdfSign.place", Some("sign"), false, place),
            (
                "sign.doc",
                "pdfIds25.signDoc",
                Some("signDoc25"),
                false,
                doc,
            ),
            ("sign.ids", "pdfIds25.ids", Some("idCard25"), false, false),
            (
                "sign.trusted",
                "pdfIds25.trusted",
                Some("trusted25"),
                false,
                false,
            ),
        ]
    }

    fn on24(&self) -> bool {
        self.profile.is_none()
    }

    // ---- Menus ---------------------------------------------------------------------------------

    fn items24(&self, rows: &[Row24]) -> (Vec<MenuItem>, Vec<Option<&'static str>>, Vec<bool>) {
        let items = rows
            .iter()
            .map(|&(cmd, key, _, checked, dim)| MenuItem {
                label: if key.contains('.') {
                    self.t(key)
                } else {
                    key.to_owned()
                },
                choice: Choice::Command(cmd.to_owned()),
                checked,
                dim,
            })
            .collect();
        let icons = rows.iter().map(|r| r.2).collect();
        let arrows = rows.iter().map(|r| r.0.starts_with(SUB24)).collect();
        (items, icons, arrows)
    }

    /// A menu of `rows` at `r` with icons at the reference's size (20 px ink at 125 %).
    pub(crate) fn build24(&self, rows: &[Row24], seps: Vec<usize>, r: [f32; 4]) -> Menu {
        let (items, icons, arrows) = self.items24(rows);
        let menu = if self.on24() {
            let look = crate::popup::MenuLook {
                icon: 19.2,
                icon_x: 6.4,
                item_h: super::READER_MENU.item_h + self.touch19(10.0),
                ..super::READER_MENU
            };
            Menu::open_with(items, r, self.size, self.scale, look)
        } else {
            self.reader_menu(items, r)
        };
        menu.with_decor(icons, seps)
            .with_arrows(arrows, self.theme.hover)
            .with_check_fill(bo_render::Rgba(216, 219, 229, 255))
            .with_icon_fn(self.icon_fn26())
    }

    fn show24(&mut self, rows: &[Row24], seps: Vec<usize>, r: [f32; 4], id: &'static str) {
        self.menu = Some((self.build24(rows, seps, r), id));
    }

    /// The menu of ribbon button `id`; `true` when round 24 has one.
    pub(crate) fn click24(&mut self, id: &'static str, r: [f32; 4]) -> bool {
        // BlueEditor has the menus of the buttons both apps share (round 26).
        if !self.on24() && !SHARED26.contains(&id) {
            return false;
        }
        // The label part of a split button opens its menu.
        if id == "form.toSheet"
            && self.twelve.at.1 < r[1] + self.px(self.look.label_y) - self.px(4.0)
        {
            return false;
        }
        if id == "menu.zoom" {
            self.open_zoom24(r);
            return true;
        }
        if id == "menu.stamp" {
            self.toggle_palette24();
            return true;
        }
        if id == "prot.sign" {
            let rows = self.sign_rows25();
            self.show24(&rows, vec![2], r, id);
            return true;
        }
        let Some((rows, seps)) = self.rows24(id) else {
            return false;
        };
        self.show24(&rows, seps, r, id);
        true
    }

    #[allow(clippy::too_many_lines)] // one table per menu
    fn rows24(&self, id: &str) -> Option<(Vec<Row24>, Vec<usize>)> {
        let draw = |t: DrawTool| self.draw.tool == Some(t);
        let fit = self.view().map(ReaderView::fit);
        let zoom = self.view().map_or(0.0, ReaderView::zoom);
        let selected = self.extra.selected.is_some();
        let has = self.view().is_some();
        let v = self.view4.reading;
        let mut rows: Vec<Row24> = match id {
            "menu.fit" => {
                let visible = self.m24.visible.is_some_and(|z| (z - zoom).abs() < 1e-3);
                let actual = fit == Some(Fit::None) && !visible && (zoom - 1.0).abs() < 1e-3;
                vec![
                    (
                        "zoom.actual",
                        "pdfReader.actualSize",
                        Some("actual"),
                        actual,
                        false,
                    ),
                    (
                        "zoom.page",
                        "pdfReader.fitPage",
                        Some("fit"),
                        fit == Some(Fit::Page),
                        false,
                    ),
                    (
                        "zoom.width",
                        "pdfReader.fitWidth",
                        Some("fitWidth"),
                        fit == Some(Fit::Width),
                        false,
                    ),
                    (
                        "zoom.visible24",
                        "pdfReader24.fitVisible",
                        Some("fitVisible"),
                        visible,
                        !has,
                    ),
                ]
            }
            "menu.rotate" => vec![
                (
                    "rotate.left",
                    "pdfReader.rotateLeft",
                    Some("rotateLeft"),
                    false,
                    false,
                ),
                (
                    "rotate.right",
                    "pdfReader.rotateRight",
                    Some("rotateRight"),
                    false,
                    false,
                ),
            ],
            "menu.drawing" => vec![
                (
                    "tool.rectangle",
                    "pdfReader.rectangle",
                    Some("rectangle"),
                    self.draw.tool.is_none() && self.tool == super::Tool::Rectangle,
                    false,
                ),
                (
                    "draw.oval",
                    "pdfDraw.oval",
                    Some("ellipse"),
                    draw(DrawTool::Oval),
                    false,
                ),
                (
                    "draw.polygon",
                    "pdfDraw.polygon",
                    Some("polygon"),
                    draw(DrawTool::Polygon),
                    false,
                ),
                (
                    "draw.cloud",
                    "pdfReader24.cloud",
                    Some("cloud"),
                    draw(DrawTool::Cloud),
                    false,
                ),
                (
                    "draw.arrow",
                    "pdfDraw.arrow",
                    Some("arrow"),
                    draw(DrawTool::Arrow),
                    false,
                ),
                (
                    "draw.line",
                    "pdfDraw.line",
                    Some("line"),
                    draw(DrawTool::Line),
                    false,
                ),
                (
                    "draw.polyline",
                    "pdfDraw.polyline",
                    Some("polyline"),
                    draw(DrawTool::Polyline),
                    false,
                ),
            ],
            "menu.measure" => vec![
                (
                    "draw.distance",
                    "pdfDraw.distance",
                    Some("distance"),
                    draw(DrawTool::Distance),
                    false,
                ),
                (
                    "draw.perimeter",
                    "pdfDraw.perimeter",
                    Some("perimeter"),
                    draw(DrawTool::Perimeter),
                    false,
                ),
                (
                    "draw.area",
                    "pdfReader24.areaPolygon",
                    Some("areaPolygon"),
                    draw(DrawTool::Area),
                    false,
                ),
                (
                    "draw.areaCircle",
                    "pdfReader24.areaCircle",
                    Some("areaCircle"),
                    draw(DrawTool::AreaCircle),
                    false,
                ),
            ],
            "menu.customStamp" => {
                let none = self.prefs6.prefs.stamps24.is_empty();
                vec![
                    (
                        "st24.create",
                        "pdfEditor12.createStamp",
                        Some("customStamp"),
                        false,
                        false,
                    ),
                    (
                        "st24.createDynamic",
                        "pdfEditor12.createDynamic",
                        Some("timestamp"),
                        false,
                        false,
                    ),
                    (
                        "stamp.image",
                        "pdfComment.stampFromImage",
                        Some("addImage"),
                        false,
                        false,
                    ),
                    (
                        "st24.manage",
                        "pdfEditor12.manageStamps",
                        Some("properties"),
                        false,
                        none,
                    ),
                    (
                        "st24.paste",
                        "pdfEditor12.pasteStamp",
                        Some("paste"),
                        false,
                        false,
                    ),
                    (
                        "st24.palette",
                        "pdfEditor12.showPalette",
                        Some("stamp"),
                        false,
                        false,
                    ),
                    (
                        "st24.favorites",
                        "pdfEditor12.favoriteStamps",
                        Some("star"),
                        false,
                        false,
                    ),
                ]
            }
            "menu.commentExport" => vec![
                (
                    "comment.exportFdf",
                    "pdfReader24.allComments",
                    Some("exportComments"),
                    false,
                    !has,
                ),
                (
                    "comment.exportSelected24",
                    "pdfReader24.selectedComments",
                    Some("selectAnnot"),
                    false,
                    !selected,
                ),
                (
                    "comment.exportText24",
                    "pdfReader24.highlightedText",
                    Some("highlight"),
                    false,
                    !has,
                ),
                (
                    "comment.exportXfdf",
                    "pdfComment.exportXfdf",
                    Some("export"),
                    false,
                    !has,
                ),
            ],
            "menu.commentOptions" => vec![
                (
                    "sub24.comments",
                    "pdfReader24.comments",
                    Some("comments"),
                    false,
                    false,
                ),
                (
                    "sub24.popups",
                    "pdfReader24.popupNotes",
                    Some("note"),
                    false,
                    false,
                ),
                (
                    "panel.comments",
                    "pdfComment.list",
                    Some("commentList"),
                    false,
                    false,
                ),
                (
                    "draw.props",
                    "pdfDraw.properties",
                    Some("properties"),
                    self.draw.props,
                    false,
                ),
            ],
            "menu.split" => {
                let on = |s: Split| self.view4.split == Some(s);
                vec![
                    (
                        "split.vertical",
                        "pdfView.splitVertical",
                        Some("splitV"),
                        on(Split::Vertical),
                        false,
                    ),
                    (
                        "split.horizontal",
                        "pdfView.splitHorizontal",
                        Some("splitH"),
                        on(Split::Horizontal),
                        false,
                    ),
                    (
                        "split.spreadsheet",
                        "pdfView.splitSpreadsheet",
                        Some("splitS"),
                        on(Split::Spreadsheet),
                        false,
                    ),
                ]
            }
            "menu.read" => vec![
                ("sub24.read", "pdfReader24.read", Some("read"), false, !has),
                (
                    "sub24.speed",
                    "pdfReader24.speed",
                    Some("autoScroll"),
                    false,
                    !self.m24.read_on,
                ),
                (
                    "sub24.volume",
                    "pdfReader24.volume",
                    Some("volume"),
                    false,
                    !self.m24.read_on,
                ),
                (
                    "read.pause",
                    "pdfView.readPause",
                    Some("pause"),
                    self.view4.paused,
                    !(v && self.m24.read_on),
                ),
            ],
            "menu.viewSetting" => vec![
                (
                    "sub24.display",
                    "pdfReader24.pageDisplay",
                    Some("grid"),
                    false,
                    false,
                ),
                (
                    "sub24.panels",
                    "pdfReader24.navPanels",
                    Some("pages"),
                    false,
                    false,
                ),
                (
                    "sub24.status",
                    "pdfReader24.statusBar",
                    Some("statusBar"),
                    false,
                    false,
                ),
            ],
            "form.export" => vec![
                (
                    "form.exportFile33",
                    "pdfRound33.formToFile",
                    Some("export"),
                    false,
                    false,
                ),
                (
                    "form.exportMail33",
                    "pdfRound33.formByMail",
                    Some("mail"),
                    false,
                    false,
                ),
            ],
            "form.toSheet" => vec![
                (
                    "form.toSheet",
                    "pdfForm12.toSheet",
                    Some("formToSheet"),
                    false,
                    !self.has_form9(),
                ),
                (
                    "form.append24",
                    "pdfReader24.appendSheet",
                    Some("import"),
                    false,
                    !self.has_form9(),
                ),
                (
                    "form.combine24",
                    "pdfForm12.combine",
                    Some("combine"),
                    false,
                    false,
                ),
            ],
            "share.mail" => vec![
                (
                    "share.mailOne24",
                    "pdfReader24.mailCurrent",
                    Some("mail"),
                    false,
                    !has,
                ),
                (
                    "share.mailAll24",
                    "pdfReader24.mailAll",
                    Some("emailReview"),
                    false,
                    self.tabs.len() < 2,
                ),
            ],
            _ => return None,
        };
        if !self.on24() && id == "menu.commentOptions" {
            // BlueEditor has the properties of comments in its Format pane.
            for r in rows.iter_mut().filter(|r| r.0 == "draw.props") {
                *r = ("cmt8.props", r.1, r.2, false, false);
            }
        }
        Some((rows, Vec::new()))
    }

    /// Rows of cascade `cmd` and its separators.
    pub(crate) fn sub24(&self, cmd: &str) -> (Vec<Row24>, Vec<usize>) {
        let v = self.view4.reading;
        let hidden = self.view().is_some_and(|v| v.hide_comments);
        let thin = self.view().is_some_and(|v| v.thin_lines);
        let has = self.view().is_some();
        let rate = self.view4.rate;
        let vol = self.m24.volume.unwrap_or(100);
        let panel = |p: Panel| self.panel_shown() == Some(p);
        let rows: Vec<Row24> = match &cmd[SUB24.len().min(cmd.len())..] {
            "insertPages" => return Self::insert_rows26(),
            name if name.starts_with("obj") => {
                let rows = crate::editor_arrange::cascade33(name).unwrap_or_default();
                let rows = rows.iter().map(|&(c, k)| (c, k, None, false, false));
                return (rows.collect(), Vec::new());
            }
            "comments" => vec![
                (
                    "comments24.show",
                    "pdfReader24.showAll",
                    Some("eye"),
                    !hidden,
                    !has,
                ),
                (
                    "comments24.hide",
                    "pdfReader24.hideAll",
                    Some("eyeOff"),
                    hidden,
                    !has,
                ),
            ],
            "popups" => vec![
                (
                    "ctx.openPopups",
                    "pdfReader24.openAll",
                    Some("note"),
                    false,
                    !has || hidden,
                ),
                (
                    "ctx.closePopups",
                    "pdfReader24.closeAll",
                    Some("close"),
                    false,
                    !has || hidden,
                ),
            ],
            "read" => vec![
                // The other rows can be used once reading is switched on, as the reference's.
                (
                    "read.activate25",
                    "pdfTabs25.activateRead",
                    Some("read"),
                    self.m24.read_on,
                    !has,
                ),
                (
                    "read.page",
                    "pdfView.readPage",
                    Some("read"),
                    false,
                    !(has && self.m24.read_on),
                ),
                (
                    "read.from",
                    "pdfView.readFrom",
                    Some("readFrom"),
                    false,
                    !(has && self.m24.read_on),
                ),
                ("read.stop", "pdfView.readStop", Some("stop"), false, !v),
            ],
            "speed" => vec![
                (
                    "read.slower",
                    "pdfView.readSlower",
                    Some("minus"),
                    false,
                    rate <= -10,
                ),
                ("read.normal", "pdfView.readNormal", None, rate == 0, false),
                (
                    "read.faster",
                    "pdfView.readFaster",
                    Some("plus"),
                    false,
                    rate >= 10,
                ),
            ],
            "volume" => vec![
                (
                    "read.quieter24",
                    "pdfReader24.quieter",
                    Some("minus"),
                    false,
                    vol <= 0,
                ),
                (
                    "read.full24",
                    "pdfReader24.fullVolume",
                    None,
                    vol == 100,
                    false,
                ),
                (
                    "read.louder24",
                    "pdfReader24.louder",
                    Some("plus"),
                    false,
                    vol >= 100,
                ),
            ],
            "display" => vec![
                ("view.grid", "pdfCtx.guides", None, self.viewx.grid, false),
                (
                    "view.rulers",
                    "pdfView.rulers",
                    None,
                    self.viewx.rulers,
                    false,
                ),
                (
                    "view.weights24",
                    "pdfReader24.lineWeights",
                    None,
                    !thin,
                    !has,
                ),
            ],
            "panels" => {
                let layers = self.view().is_some_and(|v| v.doc().layer_count() > 0);
                let mut rows: Vec<Row24> = vec![
                    (
                        "panel.bookmarks",
                        "pdfReader.bookmarks",
                        Some("bookmark"),
                        panel(Panel::Bookmarks),
                        !has,
                    ),
                    (
                        "panel.pages",
                        "pdfReader.pages",
                        Some("pages"),
                        panel(Panel::Pages),
                        !has,
                    ),
                    (
                        "panel.comments",
                        "pdfReader24.comments",
                        Some("comments"),
                        panel(Panel::Comments),
                        !has,
                    ),
                    (
                        "panel.layers",
                        "pdfPanels.layers",
                        Some("layers"),
                        panel(Panel::Layers),
                        !layers,
                    ),
                    (
                        "panel.attachments",
                        "pdfPanels.attachments",
                        Some("attach"),
                        panel(Panel::Attachments),
                        !has,
                    ),
                    (
                        "nav.security",
                        "pdfReader24.security",
                        Some("security19"),
                        panel(Panel::Security),
                        !has,
                    ),
                    (
                        "nav.articles",
                        "pdfTabs25.articles",
                        Some("articles25"),
                        panel(Panel::Articles),
                        !has,
                    ),
                    (
                        "sign.panel",
                        "pdfIds25.panel",
                        Some("signDoc25"),
                        panel(Panel::Extra),
                        !has,
                    ),
                    (
                        "panels24.hide",
                        "pdfCtx.hidePanels",
                        None,
                        false,
                        self.panel_shown().is_none(),
                    ),
                    (
                        "panels24.reset",
                        "pdfReader24.resetPanels",
                        None,
                        false,
                        !has,
                    ),
                ];
                if !self.on24() {
                    let on = panel(Panel::Fields);
                    let fields = (
                        "nav.fields",
                        "pdfRound19.fields",
                        Some("formText"),
                        on,
                        !has,
                    );
                    rows.insert(6, fields);
                    let on = panel(Panel::Report)
                        && self
                            .report_panel
                            .as_ref()
                            .is_some_and(|e| e.nav_id == "nav.xref31");
                    let refs = (
                        "nav.xref31",
                        "pdfEditor31.xrefTitle",
                        Some("crossRef"),
                        on,
                        !has,
                    );
                    rows.insert(7, refs);
                }
                let line = rows.len() - 2;
                return (rows, vec![line]);
            }
            _ => {
                let b = self.m24.bar;
                vec![
                    (
                        "bar24.show",
                        "pdfReader24.showBar",
                        Some("eye"),
                        b == Bar24::Show,
                        false,
                    ),
                    (
                        "bar24.auto",
                        "pdfReader24.autoBar",
                        Some("statusBar"),
                        b == Bar24::Auto,
                        false,
                    ),
                    (
                        "bar24.hide",
                        "pdfReader24.hideBar",
                        Some("eyeOff"),
                        b == Bar24::Hide,
                        false,
                    ),
                ]
            }
        };
        (rows, Vec::new())
    }

    /// The panel open in the active document.
    fn panel_shown(&self) -> Option<Panel> {
        self.tabs.get(self.active).and_then(|t| t.panel)
    }

    /// Home › Zoom: Zoom In and Zoom Out with icons, then the percentages.
    fn open_zoom24(&mut self, r: [f32; 4]) {
        self.open_zoom_menu(r);
        let Some((menu, _)) = self.menu.take() else {
            return;
        };
        let mut items: Vec<MenuItem> = ["in", "out"]
            .iter()
            .map(|k| MenuItem {
                label: self.t(if *k == "in" {
                    "pdfReader.zoomIn"
                } else {
                    "pdfReader.zoomOut"
                }),
                choice: Choice::Command(format!("zoom.{k}")),
                checked: false,
                dim: self.view().is_none(),
            })
            .collect();
        items.extend(
            menu.items()
                .iter()
                .filter(|i| matches!(&i.choice, Choice::Command(c) if c.starts_with("zoom.set.")))
                .cloned(),
        );
        self.menu_icons14(items, r, "menu.zoom", &["zoom", "zoomOut"]);
        self.menu = self
            .menu
            .take()
            .map(|(m, id)| (m.with_separators(vec![2]), id));
    }

    /// The page's content across the whole view: the empty margins stay outside.
    fn fit_visible24(&mut self) {
        let Some(v) = self.view_mut() else { return };
        let page = v.current_page();
        let Some(part) = v.visible_part24(page) else {
            v.set_fit(Fit::Width);
            return;
        };
        let frame = v.frame();
        // 6 pt of paper stay on each side.
        let (x0, w) = (part[0] - 6.0, (part[2] - part[0] + 12.0).max(1.0));
        let per_pt = v.px_per_pt() / v.zoom().max(1e-6);
        v.set_zoom(frame[2] / (w * per_pt));
        if let Some(r) = v.page_rect(page) {
            let dx = r[0] + x0 * v.px_per_pt() - frame[0];
            v.scroll_by(dx, 0.0);
        }
        let z = v.zoom();
        self.m24.visible = Some(z);
    }

    // ---- Commands ------------------------------------------------------------------------------

    /// Round 24's commands: `true` when handled.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn command24(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        if self.on24() && self.stamps_command24(cmd) {
            return true;
        }
        match cmd {
            c if c.starts_with(SUB24) => {}
            "zoom.visible24" => self.fit_visible24(),
            "comments24.show" | "comments24.hide" => {
                let hide = cmd == "comments24.hide";
                self.extra.selected = None;
                if let Some(v) = self.view_mut() {
                    v.hide_comments = hide;
                    v.redraw_pages();
                }
                self.forget_notes24();
            }
            "view.weights24" => {
                if let Some(v) = self.view_mut() {
                    v.thin_lines = !v.thin_lines;
                    v.redraw_pages();
                }
            }
            "bar24.show" | "bar24.auto" | "bar24.hide" => {
                self.m24.bar = match cmd {
                    "bar24.show" => Bar24::Show,
                    "bar24.auto" => Bar24::Auto,
                    _ => Bar24::Hide,
                };
                self.m24.peek = false;
                self.relayout(m);
                self.layout_doc();
            }
            "nav.security" => {
                self.toggle_panel(Panel::Security);
                self.relayout(m);
            }
            "nav.articles" => {
                self.toggle_panel(Panel::Articles);
                self.relayout(m);
            }
            "panels24.hide" => self.set_panel(None),
            "panels24.reset" => {
                self.set_panel(Some(Panel::Bookmarks));
                self.relayout(m);
            }
            "read.quieter24" | "read.louder24" | "read.full24" => {
                let now = self.m24.volume.unwrap_or(100);
                let to = match cmd {
                    "read.quieter24" => now - 20,
                    "read.louder24" => now + 20,
                    _ => 100,
                }
                .clamp(0, 100);
                self.m24.volume = Some(to);
                // 100 + volume (`Speech::control`).
                self.requests.push(ReaderRequest::SpeechControl(100 + to));
            }
            "read.activate25" => {
                self.m24.read_on = !self.m24.read_on;
                if !self.m24.read_on && self.view4.reading {
                    self.command("read.stop", m);
                }
            }
            "comment.exportSelected24" => self.export_selected24(),
            "comment.exportText24" => self.export_text24(),
            "form.append24" => self.requests.push(ReaderRequest::PickFile {
                purpose: "sheet24".into(),
                filters: vec![(self.t("pdfReader24.sheets"), "*.csv".into())],
            }),
            "form.combine24" => {
                self.m24.combine.clear();
                self.requests.push(ReaderRequest::PickFile {
                    purpose: "forms24.folder".into(),
                    filters: vec![(self.t("pdfReader24.forms"), "*.pdf".into())],
                });
            }
            "share.mailOne24" => {
                self.backstage_command8("bs.shareMail");
            }
            "share.mailAll24" => self.mail_all24(),
            "tab24.close" => {
                let a = self.active;
                self.close_tabs24(|i| i == a);
            }
            "tab24.closeAll" => self.close_tabs24(|_| true),
            "tab24.closeOthers" => {
                let (a, row) = (self.active, self.mates25(self.active));
                self.close_tabs24(|i| i != a && row.contains(&i));
            }
            "tab24.closeLeft" => {
                let (a, row) = (self.active, self.mates25(self.active));
                self.close_tabs24(|i| i < a && row.contains(&i));
            }
            "tab24.closeRight" => {
                let (a, row) = (self.active, self.mates25(self.active));
                self.close_tabs24(|i| i > a && row.contains(&i));
            }
            "tab24.copyPath" => {
                self.backstage_command8("bs.shareCopy");
            }
            "tab24.folder" => {
                self.backstage_command8("bs.shareFolder");
            }
            _ => return false,
        }
        true
    }

    pub(super) fn doc_stem24(&self) -> String {
        let name = self
            .tabs
            .get(self.active)
            .map_or("document", |t| t.name.as_str());
        match name
            .len()
            .checked_sub(4)
            .and_then(|k| name.split_at_checked(k))
        {
            Some((stem, ext)) if ext.eq_ignore_ascii_case(".pdf") => stem.to_owned(),
            _ => name.to_owned(),
        }
    }

    fn export_selected24(&mut self) {
        let Some(a) = self.extra.selected.clone() else {
            return;
        };
        let name = format!("{}.fdf", self.doc_stem24());
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        match t.view.doc().export_fdf_threads(&t.name, Some(&[a])) {
            Ok(bytes) => self.requests.push(ReaderRequest::SaveBytes { name, bytes }),
            Err(e) => self.status = e,
        }
    }

    /// The text under every highlight as a text file, page by page.
    fn export_text24(&mut self) {
        let page_label = |w: &Self, n: usize| {
            w.strings
                .fmt("pdfComment.summaryPage", &[("n", &n.to_string())])
        };
        let mut found: Vec<(usize, Vec<String>)> = Vec::new();
        if let Some(v) = self.view_mut() {
            let marks = v.doc().highlights();
            let mut layer: Option<(usize, TextLayer)> = None;
            for a in marks {
                if layer.as_ref().is_none_or(|l| l.0 != a.page) {
                    let opts = RenderOptions {
                        annotations: false,
                        ..RenderOptions::default()
                    };
                    layer = v
                        .doc_mut()
                        .render(a.page, opts)
                        .ok()
                        .map(|p| (a.page, TextLayer::new(p.chars)));
                }
                let Some((_, l)) = &layer else { continue };
                let text = v.doc().marked_text(&a, l);
                if text.is_empty() {
                    continue;
                }
                match found.last_mut() {
                    Some((p, list)) if *p == a.page => list.push(text),
                    _ => found.push((a.page, vec![text])),
                }
            }
        }
        if found.is_empty() {
            self.status = self.t("pdfReader24.noHighlights");
            return;
        }
        let mut out = String::from("\u{feff}");
        for (page, list) in found {
            out += &page_label(self, page + 1);
            out += "\r\n";
            for t in list {
                out += &t;
                out += "\r\n";
            }
            out += "\r\n";
        }
        self.requests.push(ReaderRequest::SaveBytes {
            name: format!("{}.txt", self.doc_stem24()),
            bytes: out.into_bytes(),
        });
    }

    /// One message naming every open document (`mailto:` carries no files, RFC 6068).
    fn mail_all24(&mut self) {
        let names: Vec<&str> = self.tabs.iter().map(|t| t.name.as_str()).collect();
        let body: Vec<String> = self
            .tabs
            .iter()
            .map(|t| {
                t.path
                    .as_ref()
                    .map_or_else(|| t.name.clone(), |p| p.to_string_lossy().into_owned())
            })
            .collect();
        let url = format!(
            "mailto:?subject={}&body={}",
            super::skins8::mail_escape(&names.join(", ")),
            super::skins8::mail_escape(&body.join("\r\n"))
        );
        self.requests.push(ReaderRequest::OpenUrl(url));
    }

    /// Files picked for round 24; `true` when one was ours.
    pub(crate) fn file_picked24(
        &mut self,
        purpose: &str,
        path: &std::path::Path,
        bytes: &[u8],
    ) -> bool {
        match purpose {
            "form33" => self.import_form33(bytes),
            "clipboardImage" if std::mem::take(&mut self.m24.clip_stamp) => {
                self.clip_stamp24(bytes);
            }
            "sheet24" => {
                let Some(form) = self.view().map(|v| form_values(v.doc())) else {
                    return true;
                };
                let name = path
                    .file_name()
                    .map_or_else(|| "sheet.csv".into(), |n| n.to_string_lossy().into_owned());
                let out = append_form(&String::from_utf8_lossy(bytes), &form);
                self.requests.push(ReaderRequest::SaveBytes {
                    name,
                    bytes: out.into_bytes(),
                });
            }
            "forms24" => {
                // The host passes the folder's files one by one: the sheet grows with each and
                // only the last one is asked to be saved.
                let form = PdfDocument::open(bytes.to_vec(), bo_pdfread::standard_fonts())
                    .map(|d| form_values(&d))
                    .unwrap_or_default();
                if form.is_empty() {
                    return true;
                }
                self.m24.combine.push(form);
                let name = self.t("pdfReader24.combinedName") + ".csv";
                self.requests.retain(
                    |r| !matches!(r, ReaderRequest::SaveBytes { name: n, .. } if *n == name),
                );
                self.requests.push(ReaderRequest::SaveBytes {
                    name,
                    bytes: forms_table(&self.m24.combine).into_bytes(),
                });
            }
            _ => return false,
        }
        true
    }

    // ---- Document tabs -------------------------------------------------------------------------

    /// Right click on a document tab, and the status bar coming back at the window's edge:
    /// `Some(redraw)` when handled.
    pub(crate) fn route24(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if let Some(r) = self.tab_menu25(input, m) {
            return Some(r);
        }
        if let Input::Move { y, .. } = *input {
            if self.m24.bar == Bar24::Auto && self.menu.is_none() {
                let edge = self.size.1 - self.px(if self.m24.peek { 40.0 } else { 6.0 });
                let near = y >= edge;
                if near != self.m24.peek {
                    self.m24.peek = near;
                    self.relayout(m);
                    return Some(true);
                }
            }
        }
        if self.on24() {
            self.stamps_input24(input)
        } else {
            None
        }
    }

    /// Right click on a document tab (in both apps).
    #[allow(clippy::too_many_lines)] // one entry per row
    fn tab_menu25(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        let Input::Context { x, y } = *input else {
            return None;
        };
        if self.extra.mode != super::extra::Mode::Normal || self.behind24() {
            return None;
        }
        let i = self.doc_tab_at(x, y)?;
        self.select_tab(i);
        let row = self.mates25(i);
        let (n, at) = (row.len(), row.iter().position(|&k| k == i).unwrap_or(0));
        let path = self.tabs.get(i).is_some_and(|t| t.path.is_some());
        let split = self.rows25() > 1;
        let mut rows: Vec<Row24> = vec![
            ("tab24.close", "pdfReader24.closeTab", None, false, false),
            (
                "tab24.closeAll",
                if split {
                    "pdfTabs25.closeAllGroups"
                } else {
                    "pdfReader24.closeAllTabs"
                },
                None,
                false,
                false,
            ),
            (
                "tab24.closeOthers",
                "pdfReader24.closeOthers",
                None,
                false,
                n < 2,
            ),
            (
                "tab24.closeLeft",
                "pdfReader24.closeLeft",
                None,
                false,
                at == 0,
            ),
            (
                "tab24.closeRight",
                "pdfReader24.closeRight",
                None,
                false,
                at + 1 >= n,
            ),
            ("tab24.copyPath", "pdfReader24.copyPath", None, false, !path),
            ("tab24.folder", "pdfReader24.openFolder", None, false, !path),
            ("file.print", "pdfReader24.printTab", None, false, false),
            ("tab25.printAll", "pdfTabs25.printAll", None, false, n < 2),
        ];
        for (cmd, key, on) in self.group_rows25(i) {
            rows.push((cmd, key, None, false, !on));
        }
        let (items, _, _) = self.items24(&rows);
        let menu = self
            .context_menu9(items, [x, y, 0.0, 0.0])
            .with_decor(Vec::new(), vec![5, 7, 9]);
        let menu = self.keyed_menu9(menu, &[], m);
        self.menu = Some((menu, "docTab24"));
        Some(true)
    }

    fn close_tabs24(&mut self, which: impl Fn(usize) -> bool) {
        self.m24.closing = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, _)| which(*i))
            .map(|(_, t)| t.key_base)
            .collect();
        // BlueEditor asks itself and closes them in turn (`EditorWindow::close_next25`).
        if !self.close_guard {
            self.pump_close24();
        }
    }

    /// The next tab BlueEditor has to close, if any.
    pub(crate) fn next_closing25(&mut self) -> Option<usize> {
        while let Some(key) = self.m24.closing.pop() {
            if let Some(i) = self.tabs.iter().position(|t| t.key_base == key) {
                return Some(i);
            }
        }
        None
    }

    /// Give up closing the other tabs.
    pub(crate) fn stop_closing25(&mut self) {
        self.m24.closing.clear();
    }

    /// Close the next tabs in turn; a changed document asks first and Cancel ends it.
    pub(crate) fn pump_close24(&mut self) {
        while self.close20.shown.is_none() && !self.saving24() {
            let Some(key) = self.m24.closing.pop() else {
                return;
            };
            let Some(i) = self.tabs.iter().position(|t| t.key_base == key) else {
                continue;
            };
            let keep = self.tabs.get(self.active).map(|t| t.key_base);
            if self.hold_tab20(i) {
                // Asked again after the answer: still there means it was cancelled.
                self.m24.closing.push(key);
                self.m24.closing.push(usize::MAX);
                return;
            }
            self.close_tab_now(i);
            if let Some(k) = keep.and_then(|k| self.tabs.iter().position(|t| t.key_base == k)) {
                self.active = k;
            }
        }
    }

    /// After every input: go on closing tabs once a question was answered.
    pub(crate) fn after24(&mut self) {
        if self.m24.closing.last() != Some(&usize::MAX)
            || self.close20.shown.is_some()
            || self.saving24()
        {
            return;
        }
        self.m24.closing.pop();
        let asked = self.m24.closing.pop();
        if asked.is_some_and(|k| self.tabs.iter().any(|t| t.key_base == k)) {
            self.m24.closing.clear();
        } else {
            self.pump_close24();
        }
    }

    // ---- Status bar ----------------------------------------------------------------------------

    /// The status bar takes no room and is not drawn.
    pub(crate) fn bar_gone24(&self) -> bool {
        match self.m24.bar {
            Bar24::Show => false,
            Bar24::Auto => !self.m24.peek,
            Bar24::Hide => true,
        }
    }

    /// After the status bar's controls were laid out: none of them without the bar.
    pub(crate) fn lay_bar24(&mut self) {
        if !self.bar_gone24() {
            return;
        }
        let below = self.size.1 - self.px(self.look.status_h);
        self.controls
            .retain(|c| !matches!(c.kind, Kind::Small(_)) || c.r[1] < below);
        self.page_box = [0.0; 4];
        self.zoom_box = [0.0; 4];
        self.slider = [0.0; 4];
    }
}

#[cfg(test)]
#[path = "reader_r24_tests.rs"]
mod tests;
