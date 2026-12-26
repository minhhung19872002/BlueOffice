//! Cross References panel (round 31): the links of the document to its own pages, in page
//! order, with the text under them; a click shows the link, and links whose place is gone are
//! marked. It uses the panel of the Autotag report; one of the two shows at a time.
use crate::editor_window::EditorWindow;
use crate::reader_window::{ExtraPanel, Panel};
use crate::Painter;
use bo_pdfread::CrossRef;
use bo_render::Rgba;

const FOUND: Rgba = Rgba(0x3C, 0x96, 0xA0, 255);
const GONE: Rgba = Rgba(0xC4, 0x31, 0x4B, 255);
/// Rows at most.
const MOST: usize = 1000;

#[derive(Debug, Default)]
pub(crate) struct Xrefs31 {
    /// The panel is in use.
    on: bool,
    /// Document and pages the list was made for; `None`: make it again.
    of: Option<(String, usize)>,
    list: Vec<CrossRef>,
    at: Option<usize>,
}

impl EditorWindow {
    /// The document changed.
    pub(crate) fn stale_xrefs31(&mut self) {
        self.xrefs31.of = None;
    }

    /// Give the panel up to the report.
    pub(crate) fn close_xrefs31(&mut self) {
        self.xrefs31 = Xrefs31::default();
    }

    pub(crate) fn xrefs31_on(&self) -> bool {
        self.xrefs31.on
    }

    /// Keep the panel in step with the document; false when it is not in use.
    pub(crate) fn sync_xrefs31(&mut self) -> bool {
        if !self.xrefs31.on {
            return false;
        }
        if !self.r.showing_doc() {
            if self.r.panel() == Some(Panel::Report) {
                self.r.toggle_panel(Panel::Report);
            }
            self.r.report_panel = None;
            return true;
        }
        let of = (self.doc_key33(), self.page_total());
        // Closed, it is read again when it opens.
        if self.xrefs31.of.as_ref() == Some(&of) || self.r.panel() != Some(Panel::Report) {
            return true;
        }
        let Ok((list, total)) = self.with_doc(|d| Ok(d.cross_refs(MOST))) else {
            return true;
        };
        let t = |k: &str| self.t(&format!("pdfEditor31.{k}"));
        let page = |n: usize| (n + 1).to_string();
        let mut rows: Vec<(Rgba, String, String, String)> = list
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let (color, detail) = match r.target {
                    Some(to) => (FOUND, t("xrefTo").replace("{{to}}", &page(to))),
                    None => (GONE, t("xrefGone")),
                };
                let title = if r.text.is_empty() {
                    t("xrefLink")
                } else {
                    r.text.clone()
                };
                let detail = detail.replace("{{page}}", &page(r.page));
                (color, title, detail, format!("xref31.{i}"))
            })
            .collect();
        if total > list.len() {
            let more = t("xrefMore").replace("{{count}}", &(total - list.len()).to_string());
            rows.push((Rgba(0, 0, 0, 0), more, String::new(), String::new()));
        }
        self.r.report_panel = Some(ExtraPanel {
            nav_id: "nav.xref31",
            icon: "crossRef",
            title: t("xrefTitle"),
            empty: t("xrefEmpty"),
            rows,
        });
        self.xrefs31 = Xrefs31 {
            on: true,
            of: Some(of),
            list,
            at: None,
        };
        true
    }

    /// `nav.xref31` (View › Navigation Panels) and `xref31.<n>` (a row).
    pub(crate) fn xrefs31_command(&mut self, cmd: &str) -> bool {
        if cmd == "nav.xref31" {
            // Once it is in the column the window opens and closes it like the others.
            self.xrefs31.on = true;
            self.xrefs31.of = None;
            self.r.show_panel(Panel::Report);
            self.sync_xrefs31();
            return true;
        }
        let Some(i) = cmd.strip_prefix("xref31.").and_then(|s| s.parse().ok()) else {
            return false;
        };
        if let Some(r) = self.xrefs31.list.get::<usize>(i) {
            let (page, top) = (r.page, (r.rect[1] - 40.0).max(0.0));
            self.xrefs31.at = Some(i);
            if let Some(v) = self.r.view_mut() {
                v.go_to(page, Some(top));
            }
        }
        true
    }

    /// The link chosen in the panel.
    pub(crate) fn paint_xrefs31(&self, p: &mut dyn Painter) {
        if !self.xrefs31.on || self.r.panel() != Some(Panel::Report) {
            return;
        }
        if let Some(r) = self.xrefs31.at.and_then(|i| self.xrefs31.list.get(i)) {
            self.mark_place20(p, r.page, r.rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{window, Fixed};
    use crate::reader_window::comments31::Nowhere;
    use crate::reader_window::{Panel, ReaderRequest};
    use bo_pdfread::LinkTarget;

    #[test]
    fn the_panel_lists_links_and_follows_changes() {
        let mut w = window(3);
        let link = |w: &mut crate::EditorWindow, page, to| {
            let t = LinkTarget::Page {
                index: to,
                top: None,
            };
            w.doc_edit(|d| d.add_link(page, [20.0, 30.0, 90.0, 45.0], &t))
                .expect("link");
            w.after_doc_edit();
        };
        link(&mut w, 0, 2);
        w.run("nav.xref31", &Fixed);
        assert_eq!(w.r.panel(), Some(Panel::Report));
        let rows = |w: &crate::EditorWindow| {
            let p = w.r.report_panel.as_ref().expect("panel");
            assert_eq!(p.nav_id, "nav.xref31");
            p.rows.iter().map(|r| r.2.clone()).collect::<Vec<_>>()
        };
        assert_eq!(rows(&w), ["Page 1 to page 3"]);
        link(&mut w, 2, 0);
        w.sync_report20();
        assert_eq!(rows(&w), ["Page 1 to page 3", "Page 3 to page 1"]);
        // Told to assistive technology by name, and followed from there.
        w.paint(&mut Nowhere);
        let items = w.r.accessibility31();
        assert!(items.iter().any(|i| i.name == "Cross References"));
        let mut ends = items
            .iter()
            .filter(|i| i.name.ends_with("Page 3 to page 1"));
        let row = ends.next().expect("row").key.clone();
        assert!(w.r.invoke31(&row, &Fixed));
        let asked = w.r.take_requests();
        let to = ReaderRequest::Command("xref31.1".into());
        assert!(asked.contains(&to), "{asked:?}");
        w.run("xref31.1", &Fixed);
        assert_eq!(w.view().expect("view").current_page(), 2);
        w.run("nav.xref31", &Fixed);
        assert_eq!(w.r.panel(), None);
        link(&mut w, 1, 0);
        w.run("nav.xref31", &Fixed);
        w.sync_report20();
        assert_eq!(rows(&w).len(), 3);
    }
}
