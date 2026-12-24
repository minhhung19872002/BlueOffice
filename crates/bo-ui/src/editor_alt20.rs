//! Set Alternate Text (round 20): the figures one after the other, shown on the page, each with
//! its description or marked as decoration.
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, label, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::Painter;
use bo_pdfread::TagNode;

/// A figure of the open file and what the user says about it.
#[derive(Debug, Clone)]
pub(crate) struct Figure {
    node: TagNode,
    page: Option<usize>,
    bbox: Option<[f32; 4]>,
    text: String,
    decorative: bool,
}

impl EditorWindow {
    pub(crate) fn open_alt18(&mut self) {
        let Ok(nodes) = self.with_doc(|d| Ok(d.structure())) else {
            return;
        };
        let mut list = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            if !matches!(n.kind.as_str(), "Figure" | "Formula") {
                continue;
            }
            let page = bo_pdfread::tag_page(&nodes, i);
            let bbox = page.and_then(|p| {
                let tags = self.with_doc(|d| d.page_tags(p)).ok().flatten()?;
                Some(tags.items.get(tags.item_of(i)?)?.bbox)
            });
            list.push(Figure {
                node: n.clone(),
                page,
                bbox,
                text: n.alt.clone().unwrap_or_default(),
                decorative: false,
            });
        }
        self.c18.figures = list;
        self.c18.at = 0;
        if self.c18.figures.is_empty() {
            let text = self.t(if nodes.is_empty() {
                "pdfEditor18.noTags"
            } else {
                "pdfEditor18.noFigures"
            });
            self.message18("pdfEditor18.alt", &text);
        } else {
            self.show_alt20();
        }
    }

    fn show_alt20(&mut self) {
        let (at, n) = (self.c18.at, self.c18.figures.len());
        let Some(fig) = self.c18.figures.get(at).cloned() else {
            return;
        };
        let area = self.doc_area();
        if let (Some(p), Some(v)) = (fig.page, self.r.view_mut()) {
            let seen = fig
                .bbox
                .and_then(|b| v.doc_rect_to_window(p, b))
                .is_some_and(|w| w[1] >= area[1] && w[1] + w[3] <= area[1] + area[3]);
            if !seen {
                v.go_to(p, fig.bbox.map(|b| b[1]));
            }
        }
        let t = |k: &str| self.t(k);
        let on = |b: bool| if b { On::Always } else { On::Never };
        let head = t("pdfEditor18.figure")
            .replace("{{n}}", &(at + 1).to_string())
            .replace("{{count}}", &n.to_string())
            .replace(
                "{{page}}",
                &fig.page.map_or("?".into(), |p| (p + 1).to_string()),
            );
        let c = vec![
            button("prev18", [36.0, 53.0, 44.0, 43.0], "<".into(), on(at > 0)),
            label(101.0, 76.0, head),
            button(
                "next18",
                [417.0, 53.0, 44.0, 43.0],
                ">".into(),
                on(at + 1 < n),
            ),
            label(41.0, 133.0, t("pdfEditor20.altLabel")),
            check("decor20", 268.0, 133.0, t("pdfEditor20.decorative")),
            Ctl::Edit {
                id: "alt",
                r: [41.0, 168.0, 427.0, 77.0],
                multi: true,
                on: On::If("decor20", 0),
            },
            button(
                "ok",
                [154.0, 266.0, 148.0, 41.0],
                t("pdfEditor20.saveClose"),
                On::Always,
            ),
            button(
                "cancel",
                [322.0, 266.0, 148.0, 41.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let mut f = Form::new(t("pdfEditor18.alt"), (507.0, 330.0), c)
            .with("alt", Val::Text(fig.text))
            .with("decor20", Val::Pick(usize::from(fig.decorative)))
            .focused("alt");
        // Beside the page, so that the figure can be seen.
        f.side = true;
        self.c18_open(f, Dlg18::Alt);
    }

    fn keep_alt20(&mut self, f: &Form) {
        if let Some(x) = self.c18.figures.get_mut(self.c18.at) {
            x.text = f.text("alt");
            x.decorative = f.pick("decor20") == 1;
        }
    }

    /// The arrows of the dialog.
    pub(crate) fn alt20_turn(&mut self, f: &Form, next: bool) {
        self.keep_alt20(f);
        self.form8.pop();
        let n = self.c18.figures.len();
        self.c18.at = if next {
            (self.c18.at + 1).min(n.saturating_sub(1))
        } else {
            self.c18.at.saturating_sub(1)
        };
        self.show_alt20();
    }

    pub(crate) fn alt20_ok(&mut self, f: &Form) {
        self.keep_alt20(f);
        let list = std::mem::take(&mut self.c18.figures);
        let done: Vec<(usize, [f32; 4])> = list
            .iter()
            .filter(|x| x.decorative || !x.text.trim().is_empty())
            .filter_map(|x| Some((x.page?, x.bbox?)))
            .collect();
        let (mut texts, mut decorative) = (Vec::new(), Vec::new());
        for x in list {
            if x.decorative {
                decorative.push(x.node);
            } else if x.node.alt.as_deref().unwrap_or("") != x.text.trim() {
                texts.push((x.node, x.text));
            }
        }
        if !texts.is_empty() || !decorative.is_empty() {
            let r = self.doc_edit(|d| d.describe_figures(&texts, &decorative));
            let ok = r.is_ok();
            self.edit_result(r);
            if ok {
                self.described20(&done);
            }
        }
    }

    /// The figure the dialog is about.
    pub(crate) fn paint_figure20(&self, p: &mut dyn Painter) {
        if !matches!(self.form8.last(), Some((_, FormWhat::C18(Dlg18::Alt)))) {
            return;
        }
        let fig = self.c18.figures.get(self.c18.at);
        let place = fig.and_then(|x| Some((x.page?, x.bbox?)));
        let Some((page, b)) = place else {
            return;
        };
        self.mark_place20(p, page, b);
    }
}
