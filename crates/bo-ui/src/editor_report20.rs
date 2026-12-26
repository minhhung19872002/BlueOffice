//! Report on the tags Autotag wrote (round 20): a panel beside the document with what the
//! layout did not decide and the figures without a description; a click shows the place. The
//! report belongs to the session, and it says nothing about conformance.
use crate::editor_window::EditorWindow;
use crate::reader_window::{ExtraPanel, Panel};
use crate::Painter;
use bo_pdfread::PageTags;
use bo_render::Rgba;
use std::collections::BTreeSet;

const ORANGE: Rgba = Rgba(0xD9, 0x82, 0x1B, 255);
const RED: Rgba = Rgba(0xC4, 0x31, 0x4B, 255);
/// No mark: a heading or a line of text.
const NONE: Rgba = Rgba(0, 0, 0, 0);

/// Something to look at: page, box, type and the text it begins with.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    page: usize,
    bbox: [f32; 4],
    kind: String,
    text: String,
}

/// The report of the document it was made for.
#[derive(Debug, Default)]
pub(crate) struct Report20 {
    doc: String,
    elements: usize,
    pages: usize,
    unsure: Vec<Place>,
    figures: Vec<Place>,
    /// The place shown on the page.
    at: Option<(usize, [f32; 4])>,
}

/// The repair hint for a type of tag.
fn hint(kind: &str) -> &'static str {
    match kind {
        "H" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6" => "heading",
        "Table" | "TR" | "TH" | "TD" | "THead" | "TBody" | "TFoot" => "table",
        "L" | "LI" | "Lbl" | "LBody" => "list",
        "Figure" | "Formula" => "figure",
        "Form" => "form",
        "Link" => "link",
        _ => "text",
    }
}

/// `text` in lines of at most `n` characters.
fn lines(text: &str, n: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split(' ') {
        match out.last_mut() {
            Some(l) if l.chars().count() + w.chars().count() < n => {
                l.push(' ');
                l.push_str(w);
            }
            _ => out.push(w.to_owned()),
        }
    }
    out
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0)
}

impl EditorWindow {
    /// Show the report on `pages`, just written.
    pub(crate) fn report20(&mut self, pages: &[PageTags]) {
        let place = |page: usize, t: &bo_pdfread::TagItem| Place {
            page,
            bbox: t.bbox,
            kind: t.kind.clone(),
            text: t.text.chars().take(60).collect(),
        };
        let all = || {
            pages
                .iter()
                .flat_map(|p| p.items.iter().map(|t| (p.page, t)))
        };
        self.report20 = Report20 {
            doc: self.doc_key33(),
            elements: all().filter(|(_, t)| t.kind != "Artifact").count(),
            pages: pages.len(),
            unsure: all()
                .filter(|(_, t)| !t.sure && t.kind != "Artifact")
                .map(|(p, t)| place(p, t))
                .collect(),
            figures: all()
                .filter(|(_, t)| matches!(t.kind.as_str(), "Figure" | "Formula"))
                .filter(|(_, t)| t.alt.as_deref().unwrap_or("").trim().is_empty())
                .map(|(p, t)| place(p, t))
                .collect(),
            at: None,
        };
        self.close_xrefs31();
        self.sync_report20();
        self.r.show_panel(Panel::Report);
    }

    /// Figures that have a description now, or are decoration, leave the report.
    pub(crate) fn described20(&mut self, done: &[(usize, [f32; 4])]) {
        self.report20
            .figures
            .retain(|f| !done.iter().any(|d| d.0 == f.page && near(d.1, f.bbox)));
    }

    /// The tags the report is about are gone (undo).
    pub(crate) fn recheck_report20(&mut self) {
        if !self.report20.doc.is_empty()
            && self.report20.doc == self.doc_key33()
            && self.with_doc(|d| Ok(d.structure().is_empty())) == Ok(true)
        {
            self.report20 = Report20::default();
        }
    }

    /// Keep the panel in step with the active document.
    pub(crate) fn sync_report20(&mut self) {
        if self.sync_xrefs31() {
            return;
        }
        let s = &self.report20;
        if s.doc.is_empty() || !self.r.showing_doc() || s.doc != self.doc_key33() {
            if self.r.panel() == Some(Panel::Report) {
                self.r.toggle_panel(Panel::Report);
            }
            self.r.report_panel = None;
            return;
        }
        let t = |k: &str| self.t(&format!("pdfEditor20.{k}"));
        let line = |s: String, cmd: &str| (NONE, s, String::new(), cmd.to_owned());
        let mut rows = vec![
            line(
                t("reportCount")
                    .replace("{{count}}", &s.elements.to_string())
                    .replace("{{pages}}", &s.pages.to_string()),
                "",
            ),
            (NONE, t("reportNote"), t("reportNote2"), String::new()),
        ];
        let page = |p: &Place| t("reportPage").replace("{{page}}", &(p.page + 1).to_string());
        rows.push(line(
            format!("{} ({})", t("reportUnsure"), s.unsure.len()),
            "",
        ));
        for (i, p) in s.unsure.iter().enumerate() {
            let title = format!("{}  {}", p.kind, p.text);
            let cmd = format!("acc.report.u{i}");
            rows.push((ORANGE, title.trim_end().to_owned(), page(p), cmd));
        }
        rows.push(line(
            format!("{} ({})", t("reportFigures"), s.figures.len()),
            "",
        ));
        for (i, p) in s.figures.iter().enumerate() {
            rows.push((RED, p.kind.clone(), page(p), format!("acc.report.f{i}")));
        }
        // What to do about each kind that needs a look, one row each.
        let kinds: BTreeSet<&str> = s
            .unsure
            .iter()
            .chain(&s.figures)
            .map(|p| hint(&p.kind))
            .collect();
        if !kinds.is_empty() {
            rows.push(line(t("hints"), ""));
        }
        for k in kinds {
            let text = t(&format!("hint.{k}"));
            let (name, told) = text.split_once(": ").unwrap_or(("", &text));
            let mut c = told.chars();
            let first = c.next().map(char::to_uppercase);
            let told: String = first.into_iter().flatten().chain(c).collect();
            rows.push((
                NONE,
                name.into(),
                lines(&told, 42).join("\n"),
                String::new(),
            ));
        }
        if !s.figures.is_empty() {
            rows.push((
                NONE,
                self.t("pdfEditor18.alt"),
                t("reportAlt"),
                "acc.alt".into(),
            ));
        }
        rows.push((
            NONE,
            self.t("pdfEditor18.fullCheck").replace('\u{a0}', " "),
            t("reportCheck"),
            "acc.check".into(),
        ));
        self.r.report_panel = Some(ExtraPanel {
            nav_id: "nav.report20",
            icon: "accReport",
            title: t("reportTitle"),
            empty: String::new(),
            rows,
        });
    }

    /// `acc.report.uN` / `acc.report.fN`: show the place on the page.
    pub(crate) fn report20_command(&mut self, cmd: &str) -> bool {
        let Some(id) = cmd.strip_prefix("acc.report.") else {
            return false;
        };
        let list = if id.starts_with('u') {
            &self.report20.unsure
        } else {
            &self.report20.figures
        };
        let i = id.get(1..).and_then(|s| s.parse::<usize>().ok());
        if let Some(p) = i.and_then(|i| list.get(i)).cloned() {
            self.report20.at = Some((p.page, p.bbox));
            if let Some(v) = self.r.view_mut() {
                v.go_to(p.page, Some((p.bbox[1] - 40.0).max(0.0)));
            }
        }
        true
    }

    /// The place chosen in the report.
    pub(crate) fn paint_report20(&self, p: &mut dyn Painter) {
        if self.r.panel() != Some(Panel::Report) || self.xrefs31_on() {
            return;
        }
        if let Some((page, b)) = self.report20.at {
            self.mark_place20(p, page, b);
        }
    }

    /// Box `b` of a page under a tint.
    pub(crate) fn mark_place20(&self, p: &mut dyn Painter, page: usize, b: [f32; 4]) {
        let Some(w) = self.view().and_then(|v| v.doc_rect_to_window(page, b)) else {
            return;
        };
        let area = self.doc_area();
        p.push_clip(area[0], area[1], area[2], area[3]);
        p.fill_rect(w[0], w[1], w[2], w[3], Rgba(0x3C, 0x96, 0xA0, 76));
        p.pop_clip();
    }
}
