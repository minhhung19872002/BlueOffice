//! Round 20 of BlueEditor (`docs/ui/REPORT-editor.md`, "Vòng 20"): Autotag Document, Autotag
//! Form Field and Reading Order as an editor. All three show the tags of a page as an outline
//! in a dialog beside the document, with the boxes of the elements on the page; the user
//! corrects types and order there, and nothing is written before Apply (one undo step). What
//! the layout suggests is a proposal: neither the dialog nor the checks call the result
//! conforming.
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, combo, label, radio, Ctl, Form, On, Val};
use crate::editor_window::{inside, EditorWindow};
use crate::{Input, Key, Painter, TextStyle};
use bo_pdfread::PageTags;
use bo_render::{PathSeg, Rgba};
use std::collections::BTreeSet;

/// Rows of the outline shown at once.
const ROWS: usize = 8;

/// Buttons that give the drawn area or the chosen element a type: control, type, label.
const TYPES: [(&str, &str, &str); 19] = [
    ("t20.P", "P", "text"),
    ("t20.H1", "H1", "h1"),
    ("t20.H2", "H2", "h2"),
    ("t20.H3", "H3", "h3"),
    ("t20.H4", "H4", "h4"),
    ("t20.H5", "H5", "h5"),
    ("t20.H6", "H6", "h6"),
    ("t20.L", "L", "list"),
    ("t20.Table", "Table", "table"),
    ("t20.Figure", "Figure", "figure"),
    ("t20.Caption", "Caption", "caption"),
    ("t20.Formula", "Formula", "formula"),
    ("t20.Quote", "BlockQuote", "quote"),
    ("t20.Note", "Note", "note"),
    ("t20.Reference", "Reference", "reference"),
    ("t20.Form", "Form", "formField"),
    ("t20.FigureCaption", "FigureCaption", "figureCaption"),
    ("t20.Cell", "Cell", "cell"),
    ("t20.Artifact", "Artifact", "artifact"),
];

/// What the dialog was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tags20For {
    /// Autotag Document: tags for all pages, replacing those the file has.
    Document,
    /// Autotag Form Field: elements for fields that have none.
    Fields,
    /// Reading Order: the tags of the file.
    #[default]
    Order,
}

/// What the boxes on the page show; kept while the program runs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Boxes20 {
    /// Cells of tables.
    pub cells: bool,
    /// Outlines of tables, and figures.
    pub tables: bool,
    /// One box for a list item and for paragraphs that follow each other.
    pub like: bool,
}

impl Default for Boxes20 {
    fn default() -> Self {
        Self {
            cells: true,
            tables: true,
            like: true,
        }
    }
}

/// State of the outline dialog.
#[derive(Debug, Default)]
pub(crate) struct Tags20 {
    what: Tags20For,
    /// Outlines read or proposed so far.
    pub pages: Vec<PageTags>,
    /// The user corrected something.
    touched: bool,
    /// Pages the user changed.
    changed: BTreeSet<usize>,
    /// Outline shown (index into `pages`), element chosen, first row shown.
    at: usize,
    pub row: Option<usize>,
    first: usize,
    /// Area drawn on the page, and the corner a drag started from.
    pub area: Option<[f32; 4]>,
    drag: Option<[f32; 2]>,
    /// Boxes show their place in the order instead of their type.
    numbers: bool,
    /// The file had tags when Autotag Document began.
    had: bool,
}

pub(crate) fn boxed(a: [f32; 2], b: [f32; 2]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

/// A rectangle outline.
pub(crate) fn outline(p: &mut dyn Painter, w: [f32; 4], c: Rgba) {
    let (x0, y0) = (w[0].round() + 0.5, w[1].round() + 0.5);
    let (x1, y1) = (x0 + w[2].round(), y0 + w[3].round());
    p.path(
        &[
            PathSeg::M(x0, y0),
            PathSeg::L(x1, y0),
            PathSeg::L(x1, y1),
            PathSeg::L(x0, y1),
            PathSeg::Z,
        ],
        None,
        Some((c, 1.0)),
    );
}

impl EditorWindow {
    fn tags20(&self) -> Option<&PageTags> {
        self.t20.pages.get(self.t20.at)
    }

    /// Whether the outline dialog is the one on top.
    pub(crate) fn tags20_open(&self) -> bool {
        matches!(self.form8.last(), Some((_, FormWhat::C18(Dlg18::Tags))))
    }

    /// Autotag Document: propose tags for the whole document.
    pub(crate) fn autotag20(&mut self) {
        let got = self.with_doc(|d| Ok((d.propose_tags(true)?, !d.structure().is_empty())));
        match got {
            Ok((pages, had)) => {
                let at = self.r.view().map_or(0, crate::ReaderView::current_page);
                self.open_tags20(Tags20 {
                    what: Tags20For::Document,
                    pages,
                    at,
                    had,
                    ..Tags20::default()
                });
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// The proposal for an untagged document with the blocks of `areas` in their order.
    pub(crate) fn autotag20_areas(&mut self, areas: &[(usize, [f32; 4])]) {
        self.autotag20();
        for p in &mut self.t20.pages {
            let mine: Vec<[f32; 4]> = areas
                .iter()
                .filter(|a| a.0 == p.page)
                .map(|a| a.1)
                .collect();
            p.order_areas(&mine);
        }
        if let (true, Some(a)) = (self.tags20_open(), areas.first()) {
            self.t20.at = a.0;
            self.show_tags20();
        }
    }

    /// Autotag Form Field: `Form` elements for the fields that have none.
    pub(crate) fn autotag_fields20(&mut self) {
        if self.with_doc(|d| Ok(d.structure().is_empty())) == Ok(true) {
            // Without tags there is no order to put the fields in: propose them all.
            self.autotag20();
            return;
        }
        match self.with_doc(bo_pdfread::PdfDocument::propose_field_tags) {
            Ok((pages, n)) if n > 0 => {
                let changed = pages.iter().map(|p| p.page).collect();
                self.open_tags20(Tags20 {
                    what: Tags20For::Fields,
                    pages,
                    changed,
                    ..Tags20::default()
                });
                self.t20.row = self
                    .tags20()
                    .and_then(|p| p.items.iter().position(|t| t.kind == "Form"));
                self.show_tags20();
            }
            Ok(_) => {
                let text = self.t("pdfEditor20.noFields");
                self.message18("pdfEditor18.autotagField", &text);
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Reading Order: the tags of the shown page.
    pub(crate) fn order20(&mut self) {
        let page = self.r.view().map_or(0, crate::ReaderView::current_page);
        match self.with_doc(|d| d.page_tags(page)) {
            Ok(Some(p)) => self.open_tags20(Tags20 {
                pages: vec![p],
                ..Tags20::default()
            }),
            Ok(None) => {
                let text = self.t("pdfEditor18.noTags");
                self.message18("pdfEditor18.order", &text);
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// The window is to close: the dialog beside the page goes when nothing was changed in it;
    /// false when the user has to say what becomes of the changes.
    pub(crate) fn leave_tags20(&mut self) -> bool {
        if !self.tags20_open() {
            return true;
        }
        if self.t20.touched {
            let text = self.t("pdfEditor20.finishFirst");
            self.set_status(&text);
            return false;
        }
        self.form8.pop();
        self.t20 = Tags20::default();
        true
    }

    fn open_tags20(&mut self, state: Tags20) {
        self.t20 = state;
        self.form8.push((
            Form::new(String::new(), (1.0, 1.0), Vec::new()),
            FormWhat::C18(Dlg18::Tags),
        ));
        self.show_tags20();
    }

    /// Build the dialog again from the state.
    pub(crate) fn show_tags20(&mut self) {
        if !self.tags20_open() {
            return;
        }
        let Some(p) = self.tags20() else { return };
        let page = p.page;
        if self.r.view().map(crate::ReaderView::current_page) != Some(page) {
            if let Some(v) = self.r.view_mut() {
                v.go_to(page, None);
            }
        }
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        let Some(p) = self.tags20() else { return };
        let s = &self.t20;
        let t = |k: &str| self.t(&format!("pdfEditor20.{k}"));
        let on = |b: bool| if b { On::Always } else { On::Never };
        let intro = match s.what {
            Tags20For::Document if s.had => ["introDoc", "introHad"],
            Tags20For::Document => ["introDoc", "introDoc2"],
            Tags20For::Fields => ["introFields", "introFields2"],
            Tags20For::Order => ["introOrder", "introOrder2"],
        };
        let rows: Vec<Vec<String>> = p
            .items
            .iter()
            .enumerate()
            .skip(s.first)
            .take(ROWS)
            .map(|(i, x)| {
                let text = match &x.alt {
                    Some(a) if x.text.is_empty() => format!("[{a}]"),
                    _ => x.text.chars().take(80).collect(),
                };
                vec![
                    (i + 1).to_string(),
                    format!("{}{}", "\u{2003}".repeat(x.depth.min(5)), x.kind),
                    if x.sure { String::new() } else { "?".into() },
                    text,
                ]
            })
            .collect();
        let row = s.row.filter(|r| *r < p.items.len());
        let choices = row.map_or(Vec::new(), |r| p.choices(r));
        let kind = row.map_or("", |r| p.items[r].kind.as_str());
        let at = choices.iter().position(|c| c == kind).unwrap_or(0);
        let alt = matches!(kind, "Figure" | "Formula" | "Form");
        let head = t("page")
            .replace("{{page}}", &(page + 1).to_string())
            .replace("{{pages}}", &n.to_string())
            .replace("{{count}}", &p.items.len().to_string());
        let mut c = vec![
            label(14.0, 52.0, t(intro[0])),
            label(14.0, 73.0, t(intro[1])),
            Ctl::Table {
                r: [14.0, 90.0, 507.0, 224.0],
                cols: vec![
                    ("#".into(), 40.0),
                    (self.t("pdfEditor18.colTag"), 145.0),
                    (String::new(), 22.0),
                    (self.t("pdfEditor18.colText"), 298.0),
                ],
                rows,
            },
            button(
                "t20.prev",
                [14.0, 322.0, 40.0, 30.0],
                "<".into(),
                on(page > 0),
            ),
            button(
                "t20.next",
                [58.0, 322.0, 40.0, 30.0],
                ">".into(),
                on(page + 1 < n && (s.what != Tags20For::Fields || s.at + 1 < s.pages.len())),
            ),
            label(108.0, 337.0, head),
            button(
                "t20.up",
                [310.0, 322.0, 102.0, 30.0],
                t("up"),
                on(row.is_some_and(|r| p.clone().move_item(r, true).is_some())),
            ),
            button(
                "t20.down",
                [419.0, 322.0, 102.0, 30.0],
                t("down"),
                on(row.is_some_and(|r| p.clone().move_item(r, false).is_some())),
            ),
        ];
        #[allow(clippy::cast_precision_loss)]
        for (k, (id, tag, key)) in TYPES.iter().enumerate() {
            let (x, y) = (14.0 + 128.0 * (k % 4) as f32, 362.0 + 35.0 * (k / 4) as f32);
            // A table is read from an area; the others also from the chosen element.
            let inner = matches!(*tag, "Table" | "Cell" | "FigureCaption");
            let can =
                s.area.is_some() || (!inner && kind != *tag && choices.iter().any(|c| c == tag));
            c.push(button(id, [x, y, 123.0, 30.0], t(key), on(can)));
        }
        c.extend([
            label(14.0, 557.0, t("tag")),
            combo(
                "kind",
                [64.0, 543.0, 130.0, 28.0],
                choices,
                on(row.is_some()),
            ),
            label(210.0, 557.0, t("alt")),
            Ctl::Edit {
                id: "alt20",
                r: [330.0, 543.0, 191.0, 28.0],
                multi: false,
                on: on(alt),
            },
            label(14.0, 591.0, t("show")),
            radio("show20", 0, 110.0, 591.0, t("types")),
            radio("show20", 1, 290.0, 591.0, t("numbers")),
            check("cells20", 14.0, 621.0, t("showCells")),
            check("tables20", 290.0, 621.0, t("showTables")),
            check("like20", 14.0, 651.0, t("single")),
            label(14.0, 681.0, t("unsure")),
        ]);
        if s.what == Tags20For::Order {
            c.push(button(
                "t20.clear",
                [14.0, 705.0, 215.0, 33.0],
                t("clear"),
                On::Always,
            ));
        }
        c.push(button(
            "ok",
            [287.0, 705.0, 112.0, 33.0],
            t("apply"),
            on(s.what == Tags20For::Document || !s.changed.is_empty()),
        ));
        c.push(button(
            "cancel",
            [409.0, 705.0, 112.0, 33.0],
            self.t("pdfReader.cancel"),
            On::Always,
        ));
        let title = self.t(match s.what {
            Tags20For::Document => "pdfEditor18.autotag",
            Tags20For::Fields => "pdfEditor18.autotagField",
            Tags20For::Order => "pdfEditor18.order",
        });
        let title = title.replace('\u{a0}', " ");
        let mut f = Form::new(title, (535.0, 755.0), c)
            .with("kind", Val::Pick(at))
            .with("show20", Val::Pick(usize::from(s.numbers)))
            .with("cells20", Val::Pick(usize::from(self.boxes20.cells)))
            .with("tables20", Val::Pick(usize::from(self.boxes20.tables)))
            .with("like20", Val::Pick(usize::from(self.boxes20.like)))
            .with(
                "alt20",
                Val::Text(row.and_then(|r| p.items[r].alt.clone()).unwrap_or_default()),
            )
            .with(
                "row",
                Val::Pick(
                    row.and_then(|r| r.checked_sub(s.first))
                        .unwrap_or(usize::MAX),
                ),
            );
        f.side = true;
        if let Some((old, _)) = self.form8.last_mut() {
            *old = f;
        }
    }

    /// Keep the description typed for the chosen element.
    fn keep20(&mut self) {
        let Some((f, _)) = self.form8.last() else {
            return;
        };
        let text = f.text("alt20");
        let s = &mut self.t20;
        let (Some(r), Some(p)) = (s.row, s.pages.get_mut(s.at)) else {
            return;
        };
        let Some(t) = p.items.get(r) else { return };
        if matches!(t.kind.as_str(), "Figure" | "Formula" | "Form")
            && t.alt.as_deref().unwrap_or("") != text.trim()
        {
            p.set_alt(r, &text);
            s.changed.insert(p.page);
            s.touched = true;
        }
    }

    fn choose20(&mut self, row: Option<usize>) {
        self.keep20();
        self.t20.row = row;
        if let Some(r) = row {
            if r < self.t20.first {
                self.t20.first = r;
            } else if r >= self.t20.first + ROWS {
                self.t20.first = r + 1 - ROWS;
            }
        }
        self.show_tags20();
    }

    /// Show the outline of the page before or after.
    fn turn20(&mut self, on: bool) {
        self.keep20();
        let Some(page) = self.tags20().map(|p| p.page) else {
            return;
        };
        if self.t20.what == Tags20For::Fields {
            let last = self.t20.pages.len().saturating_sub(1);
            let at = self.t20.at;
            self.t20.at = if on {
                (at + 1).min(last)
            } else {
                at.saturating_sub(1)
            };
            self.fresh20();
        } else {
            let to = if on { page + 1 } else { page.saturating_sub(1) };
            self.show_page20(to);
        }
    }

    fn fresh20(&mut self) {
        self.t20.row = None;
        self.t20.first = 0;
        self.t20.area = None;
        self.show_tags20();
    }

    fn show_page20(&mut self, page: usize) {
        self.keep20();
        let known = self.t20.pages.iter().position(|p| p.page == page);
        let at = match known {
            Some(k) => k,
            None if self.t20.what == Tags20For::Order => {
                match self.with_doc(|d| d.page_tags(page)) {
                    Ok(Some(p)) => {
                        self.t20.pages.push(p);
                        self.t20.pages.len() - 1
                    }
                    _ => return,
                }
            }
            None => return,
        };
        self.t20.at = at;
        self.fresh20();
    }

    /// A button of the dialog.
    pub(crate) fn tags20_button(&mut self, id: &str) -> bool {
        let pick = self.form8.last().map_or(0, |f| f.0.pick("row"));
        match id {
            "row" => {
                let r = self.t20.first.saturating_add(pick);
                self.t20.area = None;
                self.choose20(Some(r));
            }
            "t20.prev" => self.turn20(false),
            "t20.next" => self.turn20(true),
            "t20.up" | "t20.down" => {
                self.keep20();
                let s = &mut self.t20;
                let (Some(r), Some(p)) = (s.row, s.pages.get_mut(s.at)) else {
                    return true;
                };
                if let Some(to) = p.move_item(r, id == "t20.up") {
                    s.changed.insert(p.page);
                    s.touched = true;
                    self.t20.row = None;
                    self.choose20(Some(to));
                }
            }
            "t20.clear" => self.clear20(),
            "cancel" => {
                self.form8.pop();
                self.t20 = Tags20::default();
            }
            "ok" => return false,
            _ => {
                let Some(x) = TYPES.iter().find(|x| x.0 == id) else {
                    return false;
                };
                self.retype20(x.1);
            }
        }
        true
    }

    /// Give the drawn area, or else the chosen element, the type `kind`.
    fn retype20(&mut self, kind: &str) {
        self.keep20();
        let s = &mut self.t20;
        let Some(p) = s.pages.get_mut(s.at) else {
            return;
        };
        let page = p.page;
        if let Some(a) = s.area {
            let Some(at) = p.take_area(a, kind) else {
                let key = match kind {
                    "Table" => "noTable",
                    "Cell" => "noCells",
                    _ => "nothing",
                };
                let text = self.t(&format!("pdfEditor20.{key}"));
                self.set_status(&text);
                return;
            };
            s.area = None;
            s.row = Some(at);
        } else if let Some(r) = s.row {
            p.set_kind(r, kind);
        } else {
            return;
        }
        s.changed.insert(page);
        s.touched = true;
        let row = self.t20.row;
        // The description box belongs to the element as it was.
        self.t20.row = None;
        self.choose20(row);
    }

    fn clear20(&mut self) {
        let Some(page) = self.tags20().map(|p| p.page) else {
            return;
        };
        let r = self.doc_edit(|d| d.clear_page_tags(page));
        let ok = r.is_ok();
        self.edit_result(r);
        if !ok {
            return;
        }
        if let Ok(Some(p)) = self.with_doc(|d| d.page_tags(page)) {
            // Elements have new places in the structure: other pages are read again.
            self.t20.pages = vec![p];
            self.t20.at = 0;
            self.t20.changed.clear();
            self.t20.touched = false;
            self.fresh20();
        } else {
            self.form8.pop();
            self.t20 = Tags20::default();
        }
    }

    /// Combo boxes of the dialog: type of the chosen element, what the boxes show.
    pub(crate) fn tags20_after_input(&mut self) {
        let Some((f, _)) = self.form8.last() else {
            return;
        };
        if f.list.is_some() {
            return;
        }
        let (kind, numbers) = (f.pick("kind"), f.pick("show20") == 1);
        let on = |id: &str| f.pick(id) == 1;
        let boxes = Boxes20 {
            cells: on("cells20"),
            tables: on("tables20"),
            like: on("like20"),
        };
        self.boxes20 = boxes;
        self.t20.numbers = numbers;
        let (Some(r), Some(p)) = (self.t20.row, self.tags20()) else {
            return;
        };
        let new = p.choices(r).get(kind).cloned();
        if let Some(k) = new.filter(|k| p.items.get(r).is_some_and(|t| t.kind != *k)) {
            self.t20.area = None;
            self.retype20(&k);
        }
    }

    /// Apply: write the outlines.
    pub(crate) fn tags20_ok(&mut self, f: &Form) {
        // The dialog is closed already; the description typed last is still in it.
        self.form8.push((f.clone(), FormWhat::C18(Dlg18::Tags)));
        self.keep20();
        self.form8.pop();
        let s = std::mem::take(&mut self.t20);
        let whole = s.what == Tags20For::Document;
        let list: Vec<PageTags> = s
            .pages
            .into_iter()
            .filter(|p| whole || s.changed.contains(&p.page))
            .collect();
        let r = self.doc_edit(|d| d.apply_page_tags(&list, whole));
        let ok = r.is_ok();
        self.edit_result(r);
        if ok {
            let text = self
                .t("pdfEditor20.applied")
                .replace("{{pages}}", &list.len().to_string());
            self.set_status(&text);
            if whole {
                self.report20(&list);
            }
        }
    }

    /// Pointer on the page beside the dialog: draw an area, or choose the element clicked.
    /// `Some(false)`: the reader handles the input (scrolling).
    pub(crate) fn tags20_page_input(&mut self, input: &Input) -> Option<bool> {
        if !self.tags20_open() {
            return None;
        }
        let frame = self.form8.last().map_or([0.0; 4], |f| f.0.frame);
        let area = self.doc_area();
        match *input {
            Input::Press { x, y, .. } if !inside(frame, x, y) => {
                if self.form8.last().is_some_and(|f| f.0.list.is_some()) {
                    return None;
                }
                if inside(area, x, y) {
                    let at = self.view().and_then(|v| v.window_to_doc(x, y));
                    if let Some((page, px, py)) = at {
                        if self.tags20().map(|p| p.page) != Some(page) {
                            self.show_page20(page);
                        }
                        if self.tags20().map(|p| p.page) == Some(page) {
                            self.t20.drag = Some([px, py]);
                            self.t20.area = None;
                        }
                    }
                }
                Some(true)
            }
            Input::Drag { x, y } => {
                let a = self.t20.drag?;
                let page = self.tags20()?.page;
                let b = self.to_doc20(page, x, y)?;
                self.t20.area = Some(boxed(a, b));
                Some(true)
            }
            Input::Release { .. } => {
                let a = self.t20.drag.take()?;
                let big = self
                    .t20
                    .area
                    .filter(|r| r[2] - r[0] > 3.0 && r[3] - r[1] > 3.0);
                self.t20.area = big;
                if big.is_none() {
                    // The smallest element under the point.
                    let size = |b: [f32; 4]| (b[2] - b[0]) * (b[3] - b[1]);
                    let hit = self.tags20().and_then(|p| {
                        (0..p.items.len())
                            .filter(|i| {
                                let b = p.items[*i].bbox;
                                b[0] <= a[0] && a[0] <= b[2] && b[1] <= a[1] && a[1] <= b[3]
                            })
                            .min_by(|i, j| {
                                size(p.items[*i].bbox).total_cmp(&size(p.items[*j].bbox))
                            })
                    });
                    self.choose20(hit);
                } else {
                    self.choose20(None);
                }
                Some(true)
            }
            Input::Wheel(dy) if inside(frame, self.pointer.0, self.pointer.1) => {
                let n = self.tags20().map_or(0, |p| p.items.len());
                let last = n.saturating_sub(ROWS);
                let first = self.t20.first;
                self.keep20();
                self.t20.first = if dy < 0.0 {
                    (first + 3).min(last)
                } else {
                    first.saturating_sub(3)
                };
                self.show_tags20();
                Some(true)
            }
            Input::Wheel(_) => Some(false),
            Input::Key(k @ (Key::Up | Key::Down), _) => {
                let n = self.tags20()?.items.len();
                let r = match (self.t20.row, k) {
                    (Some(r), Key::Up) => r.saturating_sub(1),
                    (Some(r), _) => (r + 1).min(n.saturating_sub(1)),
                    (None, _) => 0,
                };
                (n > 0).then(|| {
                    self.choose20(Some(r));
                    true
                })
            }
            _ => None,
        }
    }

    /// A window point in the points of page `page`, also outside the page.
    pub(crate) fn to_doc20(&self, page: usize, x: f32, y: f32) -> Option<[f32; 2]> {
        let v = self.view()?;
        let (pr, s) = (v.page_rect(page)?, v.scale());
        let x = ((x - pr[0]) / s).clamp(0.0, pr[2] / s);
        let y = ((y - pr[1]) / s).clamp(0.0, pr[3] / s);
        let r = v.unrotate_rect(page, [x, y, x, y]);
        Some([r[0], r[1]])
    }

    /// The boxes of the outline on the page, like the reference's: grey with a name plate.
    pub(crate) fn paint_tags20(&self, p: &mut dyn Painter) {
        let (true, Some(tags), Some(v)) = (self.tags20_open(), self.tags20(), self.view()) else {
            return;
        };
        let area = self.doc_area();
        p.push_clip(area[0], area[1], area[2], area[3]);
        let style = TextStyle {
            size: 13.0,
            bold: false,
        };
        let boxes = shown_boxes(tags, self.boxes20);
        let shown: Vec<[f32; 4]> = boxes
            .iter()
            .filter_map(|b| v.doc_rect_to_window(tags.page, b.0))
            .collect();
        for (n, (b, kind)) in boxes.iter().enumerate() {
            let Some(w) = v.doc_rect_to_window(tags.page, *b) else {
                continue;
            };
            if *kind != "Table" {
                p.fill_rect(w[0], w[1], w[2], w[3], Rgba(0, 0, 0, 40));
            }
            outline(p, w, Rgba(0, 0, 0, 255));
            let name = if self.t20.numbers {
                (n + 1).to_string()
            } else {
                (*kind).to_owned()
            };
            let tw = crate::editor_form8::typed_w(&name, 12.0) + 8.0;
            let plate = plate(w, tw, n, &shown, area);
            p.fill_rect(
                plate[0],
                plate[1],
                plate[2],
                plate[3],
                Rgba(255, 255, 255, 235),
            );
            outline(p, plate, Rgba(0, 0, 0, 255));
            p.text(
                &name,
                plate[0] + 4.0,
                plate[1] + 0.5,
                style,
                Rgba(0, 0, 0, 255),
            );
        }
        let chosen = self.t20.row.and_then(|r| tags.items.get(r)).map(|t| t.bbox);
        for (r, c) in [
            (chosen, Rgba(0xE8, 0x11, 0x23, 255)),
            (self.t20.area, Rgba(0x00, 0x78, 0xD4, 255)),
        ] {
            if let Some(w) = r.and_then(|r| v.doc_rect_to_window(tags.page, r)) {
                p.fill_rect(w[0], w[1], w[2], w[3], Rgba(c.0, c.1, c.2, 28));
                outline(p, w, c);
            }
        }
        p.pop_clip();
    }
}

/// Height of a name plate.
const PLATE: f32 = 17.0;

/// Where the plate of box `n` goes: beside the box or over it when nothing else is there, so
/// that it hides no text; else in the corner of the box. The name of a box around others (a
/// table) stands over it: the names of its first cells take the place beside it.
pub(crate) fn plate(w: [f32; 4], tw: f32, n: usize, all: &[[f32; 4]], area: [f32; 4]) -> [f32; 4] {
    let y = w[1] + ((w[3].min(26.0) - PLATE) / 2.0).max(0.0);
    let free = |r: &[f32; 4]| {
        let hit = |b: &[f32; 4]| {
            r[0] < b[0] + b[2] && b[0] < r[0] + r[2] && r[1] < b[1] + b[3] && b[1] < r[1] + r[3]
        };
        // A box around this one (the table of a cell) is no obstacle.
        let holds = |b: &[f32; 4]| {
            b[0] <= w[0] + 1.0
                && b[1] <= w[1] + 1.0
                && b[0] + b[2] >= w[0] + w[2] - 1.0
                && b[1] + b[3] >= w[1] + w[3] - 1.0
        };
        let inside = r[0] >= area[0] && r[1] >= area[1];
        inside
            && !all
                .iter()
                .enumerate()
                .any(|(i, b)| i != n && !holds(b) && hit(b))
    };
    let mut places = [
        [w[0] - tw - 2.0, y, tw, PLATE],
        [w[0], w[1] - PLATE - 1.0, tw, PLATE],
        [w[0] + w[2] + 2.0, y, tw, PLATE],
    ];
    let around = all.iter().enumerate().any(|(i, b)| {
        i != n
            && b[0] >= w[0] - 1.0
            && b[1] >= w[1] - 1.0
            && b[0] + b[2] <= w[0] + w[2] + 1.0
            && b[1] + b[3] <= w[1] + w[3] + 1.0
    });
    if around {
        places.swap(0, 1);
    }
    let corner = [w[0] + 3.0, w[1] + 2.0, tw, PLATE];
    places.into_iter().find(free).unwrap_or(corner)
}

/// The boxes drawn for the elements of a page and their names, in reading order.
pub(crate) fn shown_boxes(tags: &PageTags, show: Boxes20) -> Vec<([f32; 4], &str)> {
    let mut out: Vec<([f32; 4], &str)> = Vec::new();
    // Paragraph the last box ends with.
    let mut run: Option<usize> = None;
    let mut i = 0;
    while i < tags.items.len() {
        let t = &tags.items[i];
        let kind = t.kind.as_str();
        let end = tags.end_of(i);
        let cell = matches!(kind, "TD" | "TH");
        let whole = cell
            || (kind == "LI" && show.like && !tags.items[i + 1..end].iter().any(|x| x.kind == "L"));
        let leaf = end == i + 1 || whole || kind == "Table" || matches!(kind, "Figure" | "Formula");
        let wanted = match kind {
            "Artifact" => false,
            "TD" | "TH" => show.cells,
            "Table" | "Figure" => show.tables,
            _ => leaf,
        };
        if wanted && t.bbox != [0.0; 4] {
            let joined = run
                .filter(|k| {
                    show.like && kind == "P" && end == i + 1 && tags.items[*k].depth == t.depth
                })
                .and_then(|_| {
                    let last = out.last()?.0;
                    let b = [
                        last[0].min(t.bbox[0]),
                        last[1].min(t.bbox[1]),
                        last[2].max(t.bbox[2]),
                        last[3].max(t.bbox[3]),
                    ];
                    // Not over a column gap or over something that stands between them.
                    let over = last[0] < t.bbox[2] && t.bbox[0] < last[2] && last[1] <= t.bbox[1];
                    let between = tags.items.iter().any(|x| {
                        x.kind != "P"
                            && x.bbox[0] < b[2]
                            && b[0] < x.bbox[2]
                            && x.bbox[1] < b[3]
                            && b[1] < x.bbox[3]
                    });
                    (over && !between).then_some(b)
                });
            match (joined, out.last_mut()) {
                (Some(b), Some(last)) => last.0 = b,
                _ => out.push((t.bbox, kind)),
            }
        }
        run = (wanted && kind == "P").then_some(i);
        i = if whole { end } else { i + 1 };
    }
    out
}
