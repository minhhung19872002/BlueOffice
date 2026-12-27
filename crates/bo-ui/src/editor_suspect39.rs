//! BlueEditor round 39: Suspect Results — the words the text recognition was not sure of, one
//! after another (First Suspect) or as a list (All Suspects). They are framed on the page, the
//! one in hand filled. Measured on the reference at 125 %.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{
    button, edit, label, radio, rlabel, Ctl, Form, Look28, On, Row28, Shape29, Val,
};
use crate::editor_more::blank_pdf_sized;
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::reader_view::{Fit, Layout, PdfStore};
use crate::reader_window::{paint_view29, prepare_view29};
use crate::{Painter, ReaderView};
use bo_pdfread::{GreyPage, NewImage, PdfDocument, Suspect};
use bo_render::{PathSeg, Rgba};

/// Where the piece of the page is, in the two dialogs.
const PICTURE: [f32; 4] = [18.0, 104.0, 410.0, 112.0];
const PICTURE_ALL: [f32; 4] = [18.0, 72.0, 367.0, 96.0];
/// Colours of the frames.
const RED: Rgba = Rgba(0xE0, 0x20, 0x20, 255);
const GREEN: Rgba = Rgba(0x20, 0xB0, 0x40, 90);

/// A row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line39 {
    Page(usize),
    Word(usize),
}

#[derive(Default)]
pub(crate) struct Suspects39 {
    words: Vec<Suspect>,
    /// What they are to say, and whether they are ticked.
    said: Vec<String>,
    ticked: Vec<bool>,
    at: usize,
    lines: Vec<Line39>,
    /// The picture of a page and the piece shown: word it belongs to, its view.
    page: Option<(usize, Option<GreyPage>)>,
    piece: Option<(usize, Option<ReaderView>)>,
    key: Option<usize>,
}

/// The piece of `g` round `rect` (page points) that fills a box `wide` times as wide as high.
fn piece(g: &GreyPage, rect: [f32; 4], wide: f32) -> bo_raster::codecs::Rgba {
    let k = g.dpi as f32 / 72.0;
    let (w, h) = ((rect[2] - rect[0]) * k, (rect[3] - rect[1]) * k);
    // Something of the words and lines around it.
    let high = (h * 2.4).max(w * 1.3 / wide).clamp(24.0, 2000.0);
    let (nx, ny) = ((high * wide) as usize, high as usize);
    let (cx, cy) = (rect[0].midpoint(rect[2]) * k, rect[1].midpoint(rect[3]) * k);
    let (x0, y0) = (cx - nx as f32 / 2.0, cy - ny as f32 / 2.0);
    let mut pixels = Vec::with_capacity(nx * ny * 4);
    for y in 0..ny {
        for x in 0..nx {
            let (sx, sy) = (x0 + x as f32, y0 + y as f32);
            let inside = sx >= 0.0 && sy >= 0.0 && sx < g.width as f32 && sy < g.height as f32;
            let v = if inside {
                let at = sy as usize * g.width + sx as usize;
                g.dots.get(at).copied().unwrap_or(255)
            } else {
                255
            };
            pixels.extend([v, v, v, 255]);
        }
    }
    bo_raster::codecs::Rgba {
        width: nx as u32,
        height: ny as u32,
        pixels,
    }
}

/// `img` as a page to show.
fn view_of(img: bo_raster::codecs::Rgba) -> Option<ReaderView> {
    let (w, h) = (img.width as f32, img.height as f32);
    let png = bo_raster::rgba_to_png(img)?;
    let mut d = PdfDocument::open(blank_pdf_sized(w, h), bo_pdfread::standard_fonts()).ok()?;
    d.add_image(0, [0.0, 0.0, w, h], NewImage(&png)).ok()?;
    let mut v = ReaderView::new(d);
    v.set_layout(Layout::Single);
    v.set_fit(Fit::Page);
    v.set_gap(1.0);
    Some(v)
}

/// `r` of a dialog at `frame`, in window pixels.
fn placed(r: [f32; 4], frame: [f32; 4], scale: f32) -> [f32; 4] {
    let q = |v: f32| (v * scale / 1.25).round();
    [
        frame[0] + q(r[0]) + 1.0,
        frame[1] + q(r[1]) + 1.0,
        q(r[2]) - 2.0,
        q(r[3]) - 2.0,
    ]
}

/// Doubtful words of a page by number, and what they say (`None`: no text).
type Answers = Vec<(usize, Option<String>)>;

impl EditorWindow {
    fn dialog39(&self) -> Option<(&Form, bool)> {
        match self.form8.last() {
            Some((f, FormWhat::D36(Dlg36::Suspect))) => Some((f, false)),
            Some((f, FormWhat::D36(Dlg36::Suspects))) => Some((f, true)),
            _ => None,
        }
    }

    /// The doubtful words of the document; looked for when they are asked for, as every page
    /// has to be read for them.
    fn load39(&mut self) -> usize {
        let words = self
            .with_doc(|d| {
                let n = d.page_count();
                Ok((0..n)
                    .flat_map(|i| d.suspects(i).unwrap_or_default())
                    .collect::<Vec<_>>())
            })
            .unwrap_or_default();
        let key = self.ocr39.suspects.key;
        let key = key.or_else(|| Some(self.r.new_key29()));
        self.ocr39.suspects = Suspects39 {
            said: words.iter().map(|w| w.text.clone()).collect(),
            ticked: vec![false; words.len()],
            words,
            key,
            ..Suspects39::default()
        };
        self.ocr39.suspects.words.len()
    }

    /// The menu under Suspect Results.
    pub(crate) fn suspect39_menu(&mut self) {
        let none = self.load39() == 0;
        self.menu10(
            &[
                ("ocr39.first", "pdfOcr39.first", None, none),
                ("ocr39.all", "pdfOcr39.all", None, none),
            ],
            Vec::new(),
            "conv.suspect",
        );
    }

    /// Whether the document may be changed; says so when it may not.
    fn may_settle39(&mut self) -> bool {
        let locked = self.r.locked33("conv.suspect");
        if locked {
            self.set_status(&self.t("pdfRights35.denied"));
        }
        !locked
    }

    /// First Suspect: from the page in view on.
    pub(crate) fn find39(&mut self) {
        if !self.may_settle39() {
            return;
        }
        if self.load39() == 0 {
            return self.no_more39();
        }
        let page = self.view().map_or(0, ReaderView::current_page);
        let s = &mut self.ocr39.suspects;
        s.at = s.words.iter().position(|w| w.page >= page).unwrap_or(0);
        let t = |k: &str| self.t(k);
        let all = On::Always;
        let c = vec![
            label(18.0, 62.0, t("pdfOcr39.explain")),
            label(18.0, 88.0, t("pdfOcr39.original")),
            Ctl::Frame { r: PICTURE },
            label(18.0, 236.0, t("pdfOcr39.text")),
            edit("said", [18.0, 250.0, 410.0, 28.0], all),
            radio("where", 0, 18.0, 304.0, t("pdfOcr39.searchPage")),
            radio("where", 1, 18.0, 332.0, t("pdfOcr39.searchDocument")),
            button(
                "not",
                [18.0, 358.0, 120.0, 28.0],
                t("pdfOcr39.notText"),
                all,
            ),
            button("next", [146.0, 358.0, 120.0, 28.0], t("pdfOcr39.next"), all),
            button(
                "accept",
                [274.0, 358.0, 154.0, 28.0],
                t("pdfOcr39.accept"),
                all,
            ),
            button(
                "cancel",
                [335.0, 402.0, 93.0, 28.0],
                t("pdfReader.close"),
                all,
            ),
        ];
        let mut f =
            Form::new(t("pdfOcr39.findTitle"), (446.0, 446.0), c).with("where", Val::Pick(1));
        f.default = "accept";
        f.side = true;
        self.form8.push((f, FormWhat::D36(Dlg36::Suspect)));
        self.show39();
    }

    /// All Suspects: a list.
    pub(crate) fn all39(&mut self) {
        if !self.may_settle39() {
            return;
        }
        if self.load39() == 0 {
            return self.no_more39();
        }
        let mut f = Form::new(self.t("pdfOcr39.allTitle"), (403.0, 510.0), Vec::new());
        f.default = "";
        f.side = true;
        self.form8.push((f, FormWhat::D36(Dlg36::Suspects)));
        self.show39();
    }

    fn no_more39(&mut self) {
        self.notice36(self.t("pdfEditor.suspectResults"), self.t("pdfOcr39.none"));
    }

    /// Bring the page and the dialog to the word in hand.
    fn show39(&mut self) {
        let s = &self.ocr39.suspects;
        let (Some(w), Some(said)) = (s.words.get(s.at).cloned(), s.said.get(s.at).cloned()) else {
            return;
        };
        let area = self.doc_area();
        if let Some(v) = self.r.view_mut() {
            let seen = v.doc_rect_to_window(w.page, w.rect).is_some_and(|r| {
                r[1] >= area[1]
                    && r[1] + r[3] <= area[1] + area[3]
                    && r[0] >= area[0]
                    && r[0] < area[0] + area[2]
            });
            if !seen {
                v.go_to(w.page, Some((w.rect[1] - 90.0).max(0.0)));
            }
        }
        if self.dialog39().is_some_and(|d| d.1) {
            self.fill39();
        }
        if let Some((f, _)) = self.form8.last_mut() {
            f.set("said", Val::Text(said));
        }
    }

    /// Controls and rows of All Suspects.
    fn fill39(&mut self) {
        let t = |k: &str| self.t(k);
        let s = &self.ocr39.suspects;
        let any = if s.ticked.iter().any(|x| *x) {
            On::Always
        } else {
            On::Never
        };
        let mut lines = Vec::new();
        let mut rows = Vec::new();
        let mut items = Vec::new();
        for (k, w) in s.words.iter().enumerate() {
            if k == 0 || s.words[k - 1].page != w.page {
                lines.push(Line39::Page(w.page));
                items.push(t("pdfOcr39.page").replace("{{n}}", &(w.page + 1).to_string()));
                let of = |i: &usize| s.words[*i].page == w.page;
                rows.push(Row28 {
                    check: Some((0..s.words.len()).filter(of).all(|i| s.ticked[i])),
                    shape: Shape29::Row,
                    ..Row28::default()
                });
            }
            lines.push(Line39::Word(k));
            items.push(s.said[k].clone());
            rows.push(Row28 {
                check: Some(s.ticked[k]),
                indent: 22.0,
                ..Row28::default()
            });
        }
        let at = lines.iter().position(|l| *l == Line39::Word(s.at));
        let all = On::Always;
        let count = t("pdfOcr39.count").replace("{{n}}", &s.words.len().to_string());
        let ctls = vec![
            label(18.0, 57.0, t("pdfOcr39.original")),
            Ctl::Frame { r: PICTURE_ALL },
            label(18.0, 186.0, t("pdfOcr39.text")),
            edit("said", [18.0, 200.0, 367.0, 28.0], all),
            button(
                "all",
                [18.0, 240.0, 120.0, 28.0],
                t("pdfOcr39.checkAll"),
                all,
            ),
            rlabel(385.0, 254.0, count, all),
            Ctl::ListBox {
                id: "words39",
                r: [18.0, 276.0, 367.0, 178.0],
                items,
                on: all,
            },
            button(
                "not",
                [18.0, 466.0, 110.0, 28.0],
                t("pdfOcr39.notText"),
                any,
            ),
            button(
                "accept",
                [136.0, 466.0, 110.0, 28.0],
                t("pdfOcr39.acceptAll"),
                any,
            ),
            button(
                "cancel",
                [292.0, 466.0, 93.0, 28.0],
                t("pdfReader.close"),
                all,
            ),
        ];
        self.ocr39.suspects.lines = lines;
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = ctls;
            f.looks.insert("words39", Look28 { height: 24.0, rows });
            f.set("words39", Val::Pick(at.map_or(0, |a| a + 1)));
        }
    }

    /// The text box or the list changed.
    pub(crate) fn suspect39_after_input(&mut self) {
        let Some((_, all)) = self.dialog39() else {
            return;
        };
        let Some((f, _)) = self.form8.last_mut() else {
            return;
        };
        let part = std::mem::take(&mut f.part);
        let (typed, row) = (f.text("said"), f.pick("words39"));
        let s = &mut self.ocr39.suspects;
        let mut changed = false;
        if let Some(said) = s.said.get_mut(s.at) {
            if *said != typed {
                *said = typed;
                changed = true;
            }
        }
        if !all {
            return;
        }
        let line = row.checked_sub(1).and_then(|k| s.lines.get(k)).copied();
        match line {
            Some(Line39::Word(k)) => {
                if part == 2 {
                    s.ticked[k] = !s.ticked[k];
                }
                changed |= part == 2 || s.at != k;
                s.at = k;
            }
            Some(Line39::Page(p)) => {
                let of: Vec<usize> = (0..s.words.len())
                    .filter(|i| s.words[*i].page == p)
                    .collect();
                if part == 2 {
                    let on = !of.iter().all(|i| s.ticked[*i]);
                    for i in &of {
                        s.ticked[*i] = on;
                    }
                }
                // The first word of the page.
                s.at = of.first().copied().unwrap_or(s.at);
                changed = true;
            }
            None => {}
        }
        if changed {
            self.show39();
        }
    }

    /// Buttons of the two dialogs.
    pub(crate) fn suspect39_button(&mut self, id: &str, all: bool) {
        // What was typed last.
        self.suspect39_after_input();
        let s = &mut self.ocr39.suspects;
        match id {
            "cancel" => {
                self.form8.pop();
                self.ocr39.suspects.piece = None;
                self.ocr39.suspects.page = None;
            }
            "all" => {
                let on = !s.ticked.iter().all(|x| *x);
                s.ticked.fill(on);
                self.show39();
            }
            "next" => self.next39(),
            "not" | "accept" => {
                let which: Vec<usize> = if all {
                    (0..s.words.len()).filter(|i| s.ticked[*i]).collect()
                } else {
                    vec![s.at]
                };
                self.settle39(&which, id == "accept");
            }
            _ => {}
        }
    }

    /// The next word on the page or in the document; from the last on to the first.
    fn next39(&mut self) {
        let here = self
            .dialog39()
            .is_some_and(|(f, all)| !all && f.pick("where") == 0);
        let s = &mut self.ocr39.suspects;
        let n = s.words.len();
        let page = s.words.get(s.at).map(|w| w.page);
        let next = (1..=n)
            .map(|k| (s.at + k) % n)
            .find(|k| !here || Some(s.words[*k].page) == page);
        s.at = next.unwrap_or(0);
        self.show39();
    }

    /// Words `which` say what is written, or are no text.
    fn settle39(&mut self, which: &[usize], text: bool) {
        let s = &self.ocr39.suspects;
        let mut pages: Vec<(usize, Answers)> = Vec::new();
        for k in which {
            let (Some(w), Some(said)) = (s.words.get(*k), s.said.get(*k)) else {
                continue;
            };
            let said = said.trim();
            let what = (
                w.object,
                (text && !said.is_empty()).then(|| said.to_owned()),
            );
            match pages.last_mut() {
                Some((p, list)) if *p == w.page => list.push(what),
                _ => pages.push((w.page, vec![what])),
            }
        }
        let Some(first) = which.first().copied() else {
            return;
        };
        let before = s.words.get(first).map(|w| w.page);
        let done = self.doc_edit(|d| {
            for (page, words) in &pages {
                d.settle_suspects(*page, words)?;
            }
            // One step, however many pages.
            d.merge_last_steps(pages.len());
            Ok(())
        });
        if let Err(e) = done {
            self.set_status(&e);
        }
        self.after_doc_edit();
        // The numbers of the objects may be others now; what was written elsewhere stays.
        let old = &self.ocr39.suspects;
        let kept: Vec<(usize, String, bool)> = (0..old.words.len())
            .filter(|k| !which.contains(k))
            .map(|k| (old.words[k].page, old.said[k].clone(), old.ticked[k]))
            .collect();
        let picture = self.ocr39.suspects.page.take();
        let n = self.load39();
        let s = &mut self.ocr39.suspects;
        s.page = picture;
        if kept.len() == n && (0..n).all(|k| kept[k].0 == s.words[k].page) {
            for (k, (_, said, ticked)) in kept.into_iter().enumerate() {
                s.said[k] = said;
                s.ticked[k] = ticked;
            }
        }
        if n == 0 {
            self.form8.pop();
            return self.no_more39();
        }
        s.at = first % n;
        let here = self
            .dialog39()
            .is_some_and(|(f, all)| !all && f.pick("where") == 0);
        let s = &mut self.ocr39.suspects;
        if here && before != Some(s.words[s.at].page) {
            // The page has another one before it, or none any more.
            if let Some(k) = s.words.iter().position(|w| Some(w.page) == before) {
                s.at = k;
            }
        }
        self.show39();
    }

    /// The piece of the page for the dialog; true when more is to do.
    pub(crate) fn prepare_suspect39(&mut self, store: &mut dyn PdfStore) -> bool {
        let Some((f, all)) = self.dialog39() else {
            return false;
        };
        let r = if all { PICTURE_ALL } else { PICTURE };
        let (frame, scale) = (f.frame, self.ui_scale());
        let mut s = std::mem::take(&mut self.ocr39.suspects);
        if let Some(w) = s.words.get(s.at).cloned() {
            if s.page.as_ref().is_none_or(|p| p.0 != w.page) {
                let g = self.with_doc(|d| d.grey_page(w.page)).ok().flatten();
                s.page = Some((w.page, g));
            }
            if s.piece.as_ref().is_none_or(|p| p.0 != s.at) {
                let g = s.page.as_ref().and_then(|p| p.1.as_ref());
                let v = g.and_then(|g| view_of(piece(g, w.rect, r[2] / r[3])));
                s.piece = Some((s.at, v));
            }
        }
        let mut more = false;
        if let (Some(key), Some((_, Some(v)))) = (s.key, s.piece.as_mut()) {
            v.set_frame(placed(r, frame, scale), scale);
            more = prepare_view29(v, key, store, 24);
        }
        self.ocr39.suspects = s;
        more
    }

    /// The words framed on the page.
    pub(crate) fn paint_marks39(&self, p: &mut dyn Painter) {
        let (Some(_), Some(v)) = (self.dialog39(), self.view()) else {
            return;
        };
        let a = self.doc_area();
        p.push_clip(a[0], a[1], a[2], a[3]);
        let shown = v.visible_pages();
        let s = &self.ocr39.suspects;
        for (k, w) in s.words.iter().enumerate() {
            if !shown.contains(&w.page) {
                continue;
            }
            if let Some([x, y, w, h]) = v.doc_rect_to_window(w.page, w.rect) {
                let (l, t, r, b) = (x - 1.5, y - 1.5, x + w + 1.5, y + h + 1.5);
                let edge = [
                    PathSeg::M(l, t),
                    PathSeg::L(r, t),
                    PathSeg::L(r, b),
                    PathSeg::L(l, b),
                    PathSeg::Z,
                ];
                p.path(&edge, (k == s.at).then_some(GREEN), Some((RED, 1.0)));
            }
        }
        p.pop_clip();
    }

    /// The piece of the page in the dialog.
    pub(crate) fn paint_piece39(&self, p: &mut dyn Painter) {
        let Some((f, all)) = self.dialog39() else {
            return;
        };
        let s = &self.ocr39.suspects;
        if let (Some(key), Some((_, Some(v)))) = (s.key, s.piece.as_ref()) {
            let r = if all { PICTURE_ALL } else { PICTURE };
            let r = placed(r, f.frame, self.ui_scale());
            p.fill_rect(r[0], r[1], r[2], r[3], Rgba(255, 255, 255, 255));
            paint_view29(p, v, key);
        }
    }
}

#[cfg(test)]
#[path = "editor_suspect39_tests.rs"]
mod tests;
