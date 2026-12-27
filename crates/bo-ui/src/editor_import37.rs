//! Round 37: Import as Layer — a page of another PDF laid over or under a page, on a new layer,
//! on one there is, or with the layers it has. The preview is the page as it will be.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{
    button, combo, edit, group, label, radio, rlabel, spin, Ctl, Form, On, Val,
};
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::reader_view::{Fit, Layout, PdfStore};
use crate::reader_window::{paint_view29, prepare_view29};
use crate::{Painter, ReaderRequest, ReaderView};
use bo_pdfread::{Anchor, LayerImport, LayerTo, PdfDocument, SaveOptions};

/// Units of the distances and their points; percent of the page has none.
const UNITS: [(&str, f32); 6] = [
    ("pdfEditor8.inches", 72.0),
    ("pdfImport37.percent", 0.0),
    ("pdfEditor8.centimeters", 72.0 / 2.54),
    ("pdfEditor8.millimeters", 72.0 / 25.4),
    ("pdfImport37.picas", 12.0),
    ("pdfEditor8.points", 1.0),
];

/// The preview box.
const FRAME: [f32; 4] = [587.0, 112.0, 528.0, 487.0];

/// The page of the document the preview is of: its place, its own file, and the page with the
/// import on it.
struct Shown {
    page: usize,
    plain: Vec<u8>,
    view: Option<ReaderView>,
}

/// State of the dialog.
#[derive(Default)]
pub(crate) struct Import37 {
    /// Name and file of the source.
    file: Option<(String, Vec<u8>)>,
    pages: usize,
    layered: bool,
    /// The source, and once more without its layers when they do not come along.
    source: [Option<PdfDocument>; 2],
    shown: Option<Shown>,
    /// What the preview shows.
    made: Option<LayerImport>,
    /// Key of its picture.
    key: Option<usize>,
}

impl Import37 {
    /// The source for an import to `to`.
    fn source(&mut self, to: &LayerTo) -> Result<&mut PdfDocument, String> {
        let slot = &mut self.source[usize::from(*to == LayerTo::Copy)];
        if slot.is_none() {
            let bytes = self.file.as_ref().map(|f| f.1.clone()).unwrap_or_default();
            *slot = Some(PdfDocument::open(bytes, bo_pdfread::standard_fonts())?);
        }
        slot.as_mut().ok_or_else(String::new)
    }
}

impl EditorWindow {
    pub(crate) fn open_import37(&mut self) {
        let key = self.import37.key;
        self.import37 = Import37 {
            key: key.or_else(|| Some(self.r.new_key29())),
            ..Import37::default()
        };
        let page = self.view().map_or(0, ReaderView::current_page);
        let text = |s: &str| Val::Text(s.into());
        let f = self
            .import37_form()
            .with("target", Val::Text((page + 1).to_string()))
            .with("page", text("1"))
            .with("name", text(""))
            .with("angle", text("0"))
            .with("scale", text("100"))
            .with("vdist", text("0.00"))
            .with("hdist", text("0.00"))
            .with("vunit", Val::Pick(5))
            .with("hunit", Val::Pick(5))
            .with("vfrom", Val::Pick(1))
            .with("hfrom", Val::Pick(1))
            .with("opacity", text("100"));
        self.form8.push((f, FormWhat::D36(Dlg36::Import)));
    }

    #[allow(clippy::too_many_lines)]
    fn import37_form(&self) -> Form {
        let t = |k: &str| self.t(k);
        let list = |keys: &[&str]| keys.iter().map(|k| self.t(k)).collect::<Vec<_>>();
        let (layers, headings) = self.view().map_or_else(Default::default, |v| {
            let rows = v.doc().layers();
            let names = rows.into_iter().filter(|r| r.group.is_some());
            (names.map(|r| r.label).collect(), v.doc().layer_headings())
        });
        let layers: Vec<String> = layers;
        let has = |on: bool, then: On| if on { then } else { On::Never };
        let loaded = self.import37.file.is_some();
        let radio_if = |k: usize, y: f32, key: &str, on: On| Ctl::Radio {
            id: "to",
            k,
            x: 28.0,
            y,
            label: self.t(key),
            on,
        };
        let mut groups = vec![t("pdfImport37.none")];
        let grouped = !headings.is_empty();
        groups.extend(headings);
        let units: Vec<String> = UNITS.iter().map(|u| self.t(u.0)).collect();
        let name =
            (self.import37.file.as_ref()).map_or_else(|| t("pdfImport37.noFile"), |f| f.0.clone());
        let mut c = vec![
            group(t("pdfImport37.source"), [16.0, 56.0, 552.0, 103.0]),
            label(28.0, 94.0, t("pdfImport37.file")),
            Ctl::Frame {
                r: [61.0, 80.0, 395.0, 28.0],
            },
            label(69.0, 94.0, short37(&name, 375.0)),
            button(
                "browse",
                [464.0, 80.0, 91.0, 28.0],
                t("pdfImport37.browse"),
                On::Always,
            ),
            label(28.0, 132.0, t("pdfImport37.page")),
            spin(
                "page",
                [125.0, 118.0, 64.0, 28.0],
                1.0,
                (1.0, self.import37.pages.max(1) as f32),
                has(loaded, On::Always),
            ),
            group(t("pdfImport37.options"), [16.0, 178.0, 552.0, 161.0]),
            radio("to", 0, 28.0, 213.0, t("pdfImport37.new")),
            edit("name", [194.0, 199.0, 362.0, 28.0], On::If("to", 0)),
            rlabel(187.0, 248.0, t("pdfImport37.group"), On::If("to", 0)),
            combo(
                "group",
                [194.0, 234.0, 362.0, 28.0],
                groups,
                has(grouped, On::If("to", 0)),
            ),
            radio_if(
                1,
                284.0,
                "pdfImport37.existing",
                has(!layers.is_empty(), On::Always),
            ),
            combo(
                "layer",
                [194.0, 270.0, 362.0, 28.0],
                layers,
                On::If("to", 1),
            ),
            radio_if(
                2,
                317.0,
                "pdfImport37.copy",
                has(self.import37.layered, On::Always),
            ),
            group(t("pdfImport37.position"), [16.0, 358.0, 552.0, 168.0]),
            label(28.0, 393.0, t("pdfImport37.rotation")),
            spin(
                "angle",
                [108.0, 379.0, 72.0, 28.0],
                1.0,
                (-360.0, 360.0),
                On::Always,
            ),
            label(28.0, 428.0, t("pdfImport37.scale")),
            combo(
                "relative",
                [108.0, 414.0, 184.0, 28.0],
                list(&["pdfImport37.relative", "pdfImport37.absolute"]),
                On::Always,
            ),
            spin(
                "scale",
                [299.0, 414.0, 129.0, 28.0],
                1.0,
                (1.0, 1000.0),
                On::Always,
            ),
        ];
        for (y, key, ids, places) in [
            (
                464.0,
                "pdfImport37.vertical",
                ["vdist", "vunit", "vfrom"],
                ["pdfEditor8.top2", "pdfEditor8.center", "pdfEditor8.bottom2"],
            ),
            (
                500.0,
                "pdfImport37.horizontal",
                ["hdist", "hunit", "hfrom"],
                ["pdfEditor8.left2", "pdfEditor8.center", "pdfEditor8.right2"],
            ),
        ] {
            c.push(label(28.0, y, t(key)));
            let most = 14_400.0;
            c.push(spin(
                ids[0],
                [108.0, y - 14.0, 132.0, 28.0],
                1.0,
                (-most, most),
                On::Always,
            ));
            c.push(combo(
                ids[1],
                [247.0, y - 14.0, 131.0, 28.0],
                units.clone(),
                On::Always,
            ));
            c.push(label(386.0, y, t("pdfEditor8.from")));
            c.push(combo(
                ids[2],
                [424.0, y - 14.0, 132.0, 28.0],
                list(&places),
                On::Always,
            ));
        }
        c.extend([
            group(t("pdfImport37.appearance"), [16.0, 545.0, 552.0, 102.0]),
            label(28.0, 582.0, t("pdfImport37.opacity")),
            Ctl::Slider {
                id: "opacity",
                r: [90.0, 570.0, 189.0, 24.0],
            },
            spin(
                "opacity",
                [288.0, 568.0, 62.0, 28.0],
                1.0,
                (0.0, 100.0),
                On::Always,
            ),
            label(28.0, 619.0, t("pdfImport37.order")),
            combo(
                "order",
                [90.0, 605.0, 260.0, 28.0],
                list(&["pdfImport37.front", "pdfImport37.behind"]),
                On::Always,
            ),
            group(t("pdfImport37.preview"), [575.0, 56.0, 552.0, 554.0]),
            rlabel(890.0, 91.0, t("pdfImport37.target"), On::Always),
            spin(
                "target",
                [907.0, 77.0, 72.0, 28.0],
                1.0,
                (1.0, self.page_total().max(1) as f32),
                On::Always,
            ),
            Ctl::Frame { r: FRAME },
        ]);
        c.extend(self.ok_cancel(619.0, 935.0));
        Form::new(t("pdfImport37.title"), (1143.0, 664.0), c)
    }

    /// What the dialog says.
    fn import37_asked(&self, f: &Form) -> LayerImport {
        let place = |id: &str, n: usize| (f.num(id, 1.0) as usize).clamp(1, n.max(1)) - 1;
        let page = place("target", self.page_total());
        let doc = self.view().map(ReaderView::doc);
        let info = doc.and_then(|d| d.page_info(page));
        let (w, h) = info.map_or((612.0, 792.0), |p| (p.width, p.height));
        let far = |d: &str, u: &str, whole: f32| {
            f.num(d, 0.0)
                * match UNITS.get(f.pick(u)) {
                    Some(&(_, points)) if points > 0.0 => points,
                    _ => whole / 100.0,
                }
        };
        let anchor = |id: &str| match f.pick(id) {
            0 => Anchor::Start,
            2 => Anchor::End,
            _ => Anchor::Center,
        };
        let layers = doc.map(PdfDocument::layers).unwrap_or_default();
        let to = match f.pick("to") {
            1 => {
                let mut groups = layers.iter().filter_map(|r| r.group);
                LayerTo::Existing(groups.nth(f.pick("layer")).unwrap_or(usize::MAX))
            }
            2 => LayerTo::Copy,
            _ => LayerTo::New {
                name: f.text("name").trim().to_owned(),
                group: f.pick("group").checked_sub(1),
            },
        };
        LayerImport {
            from: place("page", self.import37.pages),
            page,
            to,
            angle: f.num("angle", 0.0),
            scale: f.num("scale", 100.0).clamp(1.0, 1000.0) / 100.0,
            relative: f.pick("relative") == 0,
            across: (far("hdist", "hunit", w), anchor("hfrom")),
            along: (far("vdist", "vunit", h), anchor("vfrom")),
            opacity: (f.num("opacity", 100.0) / 100.0).clamp(0.0, 1.0),
            behind: f.pick("order") == 1,
        }
    }

    pub(crate) fn import37_button(&mut self, id: &str) {
        match id {
            "browse" => self.push(ReaderRequest::PickFile {
                purpose: "layer37".into(),
                filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
            }),
            "ok" => {
                let Some((f, _)) = self.form8.last() else {
                    return;
                };
                let asked = self.import37_asked(f);
                let nameless = matches!(&asked.to, LayerTo::New { name, .. } if name.is_empty());
                let need = if self.import37.file.is_none() {
                    "pdfImport37.needFile"
                } else if nameless {
                    "pdfImport37.needName"
                } else {
                    self.form8.pop();
                    let mut s = std::mem::take(&mut self.import37);
                    match s.source(&asked.to) {
                        Ok(src) => self.change_layers36(|d| d.import_layer(src, &asked)),
                        Err(e) => self.set_status(&e),
                    }
                    self.import37.key = s.key;
                    return;
                };
                self.notice36(self.t("pdfImport37.title"), self.t(need));
            }
            _ => {
                self.form8.pop();
                self.import37 = Import37 {
                    key: self.import37.key,
                    ..Import37::default()
                };
            }
        }
    }

    /// The source file was chosen; false for a file with another purpose.
    pub(crate) fn import37_picked(&mut self, purpose: &str, name: &str, bytes: &[u8]) -> bool {
        if purpose != "layer37" {
            return false;
        }
        let top = self.form8.last();
        if !top.is_some_and(|f| matches!(f.1, FormWhat::D36(Dlg36::Import))) {
            return true;
        }
        if PdfDocument::needs_password(bytes) {
            self.notice36(self.t("pdfImport37.title"), self.t("pdfImport37.locked"));
            return true;
        }
        match PdfDocument::open(bytes.to_vec(), bo_pdfread::standard_fonts()) {
            Ok(d) => {
                let s = &mut self.import37;
                s.pages = d.page_count();
                s.layered = d.layer_count() > 0;
                s.file = Some((name.to_owned(), bytes.to_vec()));
                s.source = [None, Some(d)];
                s.made = None;
                let mut f = self.import37_form();
                if let Some((old, _)) = self.form8.last_mut() {
                    f.vals.clone_from(&old.vals);
                    f.set("page", Val::Text("1".into()));
                    if f.pick("to") == 2 && !self.import37.layered {
                        f.set("to", Val::Pick(0));
                    }
                    *old = f;
                }
            }
            Err(e) => self.notice36(self.t("pdfImport37.title"), e),
        }
        true
    }

    /// Bring the preview up to date with the dialog; true when more is to do.
    pub(crate) fn prepare_import37(&mut self, store: &mut dyn PdfStore) -> bool {
        let shown = |f: &&(Form, FormWhat)| matches!(f.1, FormWhat::D36(Dlg36::Import));
        let Some((f, _)) = self.form8.iter().find(shown) else {
            return false;
        };
        let frame = f.frame;
        let asked = self.import37_asked(f);
        let mut s = std::mem::take(&mut self.import37);
        if s.shown.as_ref().is_none_or(|v| v.page != asked.page) {
            let one = |d: &PdfDocument| d.extract_pages(&[asked.page], SaveOptions::default());
            let plain = self.view().map(|v| one(v.doc()));
            s.shown = plain.and_then(Result::ok).map(|plain| Shown {
                page: asked.page,
                plain,
                view: None,
            });
            s.made = None;
        }
        if s.made.as_ref() != Some(&asked) {
            let layers = self.view().map(|v| v.doc().layers()).unwrap_or_default();
            let on: Vec<(usize, bool)> = (layers.iter())
                .filter_map(|r| r.group.map(|g| (g, r.on)))
                .collect();
            let plain = s
                .shown
                .as_ref()
                .map(|v| v.plain.clone())
                .unwrap_or_default();
            let made = PdfDocument::open(plain, bo_pdfread::standard_fonts()).map(|mut d| {
                for (g, on) in on {
                    d.set_layer_on(g, on);
                }
                if s.file.is_some() {
                    let at = LayerImport {
                        page: 0,
                        ..asked.clone()
                    };
                    let done = s.source(&asked.to).and_then(|src| d.import_layer(src, &at));
                    if let Err(e) = done {
                        self.set_status(&e);
                    }
                }
                d
            });
            if let Some(v) = s.shown.as_mut() {
                v.view = made.ok().map(|d| {
                    let mut v = ReaderView::new(d);
                    v.set_layout(Layout::Single);
                    v.set_fit(Fit::Page);
                    v.set_gap(1.0);
                    v
                });
            }
            s.made = Some(asked);
        }
        let scale = self.ui_scale();
        let mut more = false;
        if let (Some(key), Some(v)) = (s.key, s.shown.as_mut().and_then(|v| v.view.as_mut())) {
            v.set_frame(box37(frame, scale), scale);
            more = prepare_view29(v, key, store, 24);
        }
        self.import37 = s;
        more
    }

    /// The page as it will be, in the box of the dialog.
    pub(crate) fn paint_import37(&self, p: &mut dyn Painter) {
        let Some((f, FormWhat::D36(Dlg36::Import))) = self.form8.last() else {
            return;
        };
        let view = self.import37.shown.as_ref().and_then(|s| s.view.as_ref());
        if let (Some(key), Some(v)) = (self.import37.key, view) {
            let r = box37(f.frame, self.ui_scale());
            p.fill_rect(r[0], r[1], r[2], r[3], bo_render::Rgba(224, 224, 224, 255));
            paint_view29(p, v, key);
        }
    }
}

/// `name` cut to `width`.
fn short37(name: &str, width: f32) -> String {
    let wide = |s: &str| crate::editor_form8::text_w(s, 14.4) > width;
    let mut out = name.to_owned();
    while wide(&out) {
        let keep = out.chars().count().saturating_sub(2);
        out = out.chars().take(keep).collect::<String>() + "…";
    }
    out
}

/// The inside of the preview box, for a dialog at `frame`.
fn box37(frame: [f32; 4], scale: f32) -> [f32; 4] {
    let q = |v: f32| (v * scale / 1.25).round();
    [
        frame[0] + q(FRAME[0]) + 1.0,
        frame[1] + q(FRAME[1]) + 1.0,
        q(FRAME[2]) - 2.0,
        q(FRAME[3]) - 2.0,
    ]
}

#[cfg(test)]
#[path = "editor_import37_tests.rs"]
mod tests;
