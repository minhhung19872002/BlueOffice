//! BlueReader's File › Properties as the reference shows its pages (round 28, a child of
//! `reader_window`): Security (method, then what the document allows), Fonts (a tree that
//! opens), Advanced (print presets, language and binding) and a custom entry of the
//! information dictionary. Places measured at 125 %.
use super::ids25::Dlg;
use super::ReaderWindow;
use crate::editor_bsprops12::{base_font, encoding_name, LANGS};
use crate::editor_form8::{button, edit, label, Form, On};
use crate::{Painter, TextStyle};
use bo_pdfread::PrintPresets;
use bo_render::{PathSeg, Rgba};

const TEXT: Rgba = Rgba(0x22, 0x22, 0x22, 255);
const MUTED: Rgba = Rgba(0x70, 0x70, 0x70, 255);
const DIM: Rgba = Rgba(0xB4, 0xB4, 0xB4, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const FRAME: Rgba = Rgba(0xC7, 0xCC, 0xD9, 255);
const DIM_FRAME: Rgba = Rgba(0xE6, 0xE8, 0xEE, 255);

/// State of the pages.
#[derive(Debug, Default)]
pub(crate) struct Props28 {
    /// Fonts whose lines are folded away (by place).
    folded: Vec<usize>,
    /// The open list of Advanced.
    open: Option<&'static str>,
}

impl Props28 {
    /// Whether the lines of font `k` are folded away.
    pub(super) fn folded31(&self, k: usize) -> bool {
        self.folded.contains(&k)
    }
}

/// What the document allows (ISO 32000-2, Table 22): label, bit.
const RIGHTS: [(&str, u32); 9] = [
    ("pdfEditor12.rPrinting", 3),
    ("pdfEditor12.rChanging", 4),
    ("pdfEditor12.rAssembly", 11),
    ("pdfEditor12.rCopying", 5),
    ("pdfEditor12.rAccessibility", 10),
    ("pdfEditor12.rExtraction", 5),
    ("pdfEditor12.rCommenting", 6),
    ("pdfEditor12.rFilling", 9),
    ("pdfEditor12.rSigning", 9),
];

/// Drawing state of a page.
struct Pen {
    sc: f32,
    top: f32,
    item: TextStyle,
    row: TextStyle,
    small: TextStyle,
}

impl Pen {
    fn q(&self, v: f32) -> f32 {
        (v / 1.25 * self.sc).round()
    }
    fn y(&self, v: f32) -> f32 {
        self.top + self.q(v - 94.0)
    }
    /// `text` centred on `yc` (125 % window pixels), its left edge at `x`.
    fn text(&self, p: &mut dyn Painter, s: &str, at: (f32, f32), st: TextStyle, c: Rgba) {
        let y = (self.y(at.1) - st.size * 1.33 / 2.0).round();
        p.text(s, self.q(at.0), y, st, c);
    }
}

impl ReaderWindow {
    /// Clicks of these pages; `true` when `cmd` (after `f27.`) is one.
    pub(super) fn props28_command(&mut self, cmd: &str) -> bool {
        let was = self.props28.open.take();
        if let Some(k) = cmd.strip_prefix("font").and_then(|k| k.parse().ok()) {
            let folded = &mut self.props28.folded;
            match folded.iter().position(|f| *f == k) {
                Some(i) => drop(folded.remove(i)),
                None => folded.push(k),
            }
            return true;
        }
        let list = cmd.strip_prefix("adv.");
        match (cmd, list) {
            ("custom", _) => self.ask_custom28(),
            (_, Some("lang")) => self.props28.open = (was != Some("lang")).then_some("lang"),
            (_, Some("binding")) => {
                self.props28.open = (was != Some("binding")).then_some("binding");
            }
            (_, Some(pick)) => {
                let Some((id, k)) = pick.split_once('.') else {
                    return true;
                };
                let k: usize = k.parse().unwrap_or(0);
                let lang = LANGS.get(k).copied().unwrap_or("");
                self.set_presets28(|p| {
                    if id == "lang" {
                        p.language = lang.to_owned();
                    } else {
                        p.binding = k.min(1);
                    }
                });
            }
            _ => return false,
        }
        true
    }

    fn set_presets28(&mut self, change: impl FnOnce(&mut PrintPresets)) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        let before = t.view.doc().print_presets();
        let mut now = before.clone();
        change(&mut now);
        if now == before {
            return;
        }
        match t.view.doc_mut().set_print_presets(&now) {
            Ok(()) => self.document_changed(),
            Err(e) => self.status = e,
        }
    }

    /// Custom: a name and a value for the information dictionary (ISO 32000-2, 14.3.3).
    fn ask_custom28(&mut self) {
        let t = |k: &str| self.t(k);
        let c = vec![
            label(24.0, 70.0, t("pdfEditor12.customName")),
            edit("name", [24.0, 90.0, 405.0, 29.0], On::Always),
            label(24.0, 140.0, t("pdfEditor12.customValue")),
            edit("value", [24.0, 160.0, 405.0, 29.0], On::Always),
            button(
                "ok",
                [231.0, 214.0, 94.0, 30.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [335.0, 214.0, 94.0, 30.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor12.customTitle"), (453.0, 264.0), c);
        self.push25(f.focused("name"), Dlg::Custom28);
    }

    /// OK of the custom entry.
    pub(super) fn custom_ok28(&mut self) {
        let Some((f, Dlg::Custom28)) = self.ids25.dlg.last() else {
            return;
        };
        let name = f.text("name").trim().replace(' ', "");
        let value = f.text("value").trim().to_owned();
        self.pop25();
        if name.is_empty() {
            return;
        }
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        match t.view.doc_mut().set_info(&name, &value) {
            Ok(()) => self.document_changed(),
            Err(e) => self.status = e,
        }
    }

    /// Security (1), Fonts (2) or Advanced (3).
    pub(super) fn paint_props28(
        &mut self,
        p: &mut dyn Painter,
        sub: usize,
        top: f32,
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let sc = self.scale;
        let style = |v: f32| TextStyle {
            size: v / 1.375 * sc,
            bold: false,
        };
        let pen = Pen {
            sc,
            top,
            item: style(17.0),
            row: style(15.0),
            small: style(14.0),
        };
        match sub {
            1 => self.security28(p, &pen),
            2 => self.fonts28(p, &pen, hits),
            _ => self.advanced28(p, &pen, hits),
        }
    }

    fn security28(&self, p: &mut dyn Painter, pen: &Pen) {
        let info = self.view().map(|v| v.doc().doc_info()).unwrap_or_default();
        let open = info.security.is_empty();
        let method = if open {
            self.t("pdfEditor12.noProtection")
        } else {
            info.security.clone()
        };
        let head = self.t("pdfRound28.securityMethod");
        pen.text(p, &head, (690.0, 208.0), pen.item, TEXT);
        pen.text(p, &method, (690.0, 271.0), pen.row, TEXT);
        let head = self.t("pdfEditor12.restrictions");
        pen.text(p, &head, (683.0, 316.0), pen.item, TEXT);
        let bits = info.permissions.unwrap_or(-1);
        for (k, (key, bit)) in RIGHTS.iter().enumerate() {
            let y = 351.0 + 45.0 * k as f32;
            pen.text(p, &self.t(key), (683.0, y), pen.row, TEXT);
            let on = open || bits & (1 << (bit - 1)) != 0;
            let key = if on {
                "pdfEditor12.allowed"
            } else {
                "pdfEditor12.notAllowed"
            };
            pen.text(p, &self.t(key), (1053.0, y), pen.row, TEXT);
        }
    }

    fn fonts28(&self, p: &mut dyn Painter, pen: &Pen, hits: &mut Vec<([f32; 4], String)>) {
        let mut fonts = self.view().map(|v| v.doc().font_list());
        let fonts = fonts.get_or_insert_with(Vec::new);
        fonts.sort_by(|a, b| base_font(&a.name).cmp(base_font(&b.name)));
        if fonts.is_empty() {
            pen.text(
                p,
                &self.t("pdfProps.noFonts"),
                (671.0, 190.0),
                pen.row,
                MUTED,
            );
        }
        let mut y = 190.0;
        for (k, f) in fonts.iter().enumerate() {
            let open = !self.props28.folded.contains(&k);
            let (x, yc, b) = (pen.q(677.0), pen.y(y), pen.q(11.0));
            let by = yc - (b / 2.0).floor();
            p.fill_rect(x, by, b, b, Rgba(0x91, 0x91, 0x91, 255));
            p.fill_rect(x + 1.0, by + 1.0, b - 2.0, b - 2.0, WHITE);
            let arm = b - 4.0;
            let half = (b / 2.0).floor();
            p.fill_rect(x + 2.0, by + half, arm, 1.0, TEXT);
            if !open {
                p.fill_rect(x + half, by + 2.0, 1.0, arm, TEXT);
            }
            pen.text(p, base_font(&f.name), (693.0, y), pen.small, TEXT);
            let hit = [x - 3.0, by - 3.0, pen.q(300.0), b + 6.0];
            hits.push((hit, format!("f27.font{k}")));
            y += 22.0;
            if !open {
                continue;
            }
            let from = by + b + 1.0;
            for line in self.font_lines28(f) {
                let ly = pen.y(y);
                p.fill_rect(pen.q(699.0), ly, pen.q(8.0), 1.0, DIM);
                pen.text(p, &line, (711.0, y), pen.small, TEXT);
                y += 22.0;
            }
            let to = pen.y(y - 22.0);
            p.fill_rect(pen.q(699.0), from, 1.0, (to - from).max(0.0), DIM);
        }
    }

    /// Lines under a font: type, encoding, and the face it is drawn with when the file has none.
    fn font_lines28(&self, f: &bo_pdfread::FontInfo) -> Vec<String> {
        let line = |key: &str, v: &str| format!("{}{v}", self.t(key));
        let mut v = vec![
            line("pdfEditor12.fType", &f.kind),
            line("pdfEditor12.fEncoding", encoding_name(&f.encoding)),
        ];
        let face = || self.view()?.doc().substitute_font(&f.name);
        if let Some(face) = (!f.embedded).then(face).flatten() {
            v.push(line("pdfEditor12.fActual", &face));
            v.push(line("pdfEditor12.fActualType", "TrueType"));
        } else {
            let how = self.t(match (f.embedded, f.name.contains('+')) {
                (true, true) => "pdfEditor12.embeddedSubset",
                (true, false) => "pdfEditor12.yes",
                _ => "pdfEditor12.no",
            });
            v.push(line("pdfEditor12.fEmbedded", &how));
        }
        v
    }

    fn advanced28(&self, p: &mut dyn Painter, pen: &Pen, hits: &mut Vec<([f32; 4], String)>) {
        let set = self.view().map(|v| v.doc().print_presets());
        let set = set.unwrap_or_default();
        let t = |k: &str| self.t(k);
        pen.text(
            p,
            &t("pdfEditor12.printPresets"),
            (671.0, 189.0),
            pen.item,
            TEXT,
        );
        let scaling = t(["pdfEditor12.default", "pdfEditor12.none"][set.scaling.min(1)]);
        let duplex = t([
            "pdfEditor12.simplex",
            "pdfEditor12.duplexShort",
            "pdfEditor12.duplexLong",
        ][set.duplex.min(2)]);
        let copies = if set.copies == 0 {
            String::new()
        } else {
            set.copies.to_string()
        };
        // A reader shows the print presets; it does not change them (as the reference).
        for (key, value, y) in [
            ("pdfEditor12.pageScaling", &scaling, 237.0),
            ("pdfEditor12.duplexMode", &duplex, 271.0),
            ("pdfEditor12.numCopies", &copies, 306.0),
        ] {
            pen.text(p, &t(key), (671.0, y), pen.row, TEXT);
            Self::list_box28(p, pen, y, value, false);
        }
        pen.text(p, &t("pdfEditor12.pages"), (671.0, 340.0), pen.row, TEXT);
        let n = self.view().map_or(0, crate::ReaderView::page_count);
        let r = [pen.q(946.0), pen.y(328.0), pen.q(135.0), pen.q(28.0)];
        Self::frame28(p, r, DIM_FRAME);
        pen.text(p, &set.pages, (951.0, 342.0), pen.row, DIM);
        pen.text(p, &format!("/  {n}"), (1092.0, 342.0), pen.row, TEXT);
        pen.text(p, &t("pdfEditor12.sample"), (946.0, 377.0), pen.small, TEXT);
        pen.text(
            p,
            &t("pdfEditor12.paperSource"),
            (671.0, 408.0),
            pen.row,
            TEXT,
        );
        let (bx, by, b) = (pen.q(946.0), pen.y(402.0), pen.q(17.0));
        Self::frame28(p, [bx, by, b, b], DIM);
        if set.tray_by_size {
            let tick = [
                PathSeg::M(bx + b * 0.24, by + b * 0.52),
                PathSeg::L(bx + b * 0.42, by + b * 0.7),
                PathSeg::L(bx + b * 0.77, by + b * 0.32),
            ];
            p.path(&tick, None, Some((MUTED, 1.4)));
        }
        pen.text(
            p,
            &t("pdfEditor12.readingOptions"),
            (671.0, 476.0),
            pen.item,
            TEXT,
        );
        let langs: Vec<String> = (0..LANGS.len())
            .map(|k| t(&format!("pdfEditor12.lang{k}")))
            .collect();
        let lang = LANGS.iter().position(|l| *l == set.language);
        // A language that is not in the list shows its tag.
        let shown = lang.map_or_else(|| set.language.clone(), |k| langs[k].clone());
        let edges = vec![t("pdfEditor12.leftEdge"), t("pdfEditor12.rightEdge")];
        let edge = set.binding.min(1);
        let rows = [
            ("lang", "pdfEditor12.language", shown, langs, lang, 523.0),
            (
                "binding",
                "pdfEditor12.binding",
                edges[edge].clone(),
                edges,
                Some(edge),
                557.0,
            ),
        ];
        let mut open = None;
        for (id, key, value, items, k, y) in rows {
            pen.text(p, &t(key), (671.0, y), pen.row, TEXT);
            let r = Self::list_box28(p, pen, y, &value, true);
            hits.push((r, format!("f27.adv.{id}")));
            if self.props28.open == Some(id) {
                open = Some((id, items, k, r));
            }
        }
        let Some((id, items, k, r)) = open else {
            return;
        };
        let h = pen.q(26.0);
        let box_ = [r[0], r[1] + r[3], r[2], h * items.len() as f32 + 2.0];
        Self::frame28(p, box_, FRAME);
        for (j, name) in items.iter().enumerate() {
            let y = box_[1] + 1.0 + h * j as f32;
            let line = [r[0] + 1.0, y, r[2] - 2.0, h];
            if Some(j) == k {
                let band = Rgba(228, 231, 240, 255);
                p.fill_rect(line[0], line[1], line[2], line[3], band);
            }
            let ty = (y + (h - pen.row.size * 1.33) / 2.0).round();
            p.text(name, r[0] + pen.q(5.0), ty, pen.row, TEXT);
            // Before what lies under the list.
            hits.insert(0, (line, format!("f27.adv.{id}.{j}")));
        }
    }

    fn frame28(p: &mut dyn Painter, r: [f32; 4], edge: Rgba) {
        p.fill_rect(r[0], r[1], r[2], r[3], edge);
        p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, WHITE);
    }

    /// A drop-down box centred on `y`; its rectangle.
    fn list_box28(p: &mut dyn Painter, pen: &Pen, y: f32, value: &str, on: bool) -> [f32; 4] {
        let r = [pen.q(946.0), pen.y(y - 14.0), pen.q(225.0), pen.q(29.0)];
        let (edge, ink) = if on { (FRAME, TEXT) } else { (DIM_FRAME, DIM) };
        Self::frame28(p, r, edge);
        p.push_clip(r[0], r[1], r[2] - pen.q(24.0), r[3]);
        pen.text(p, value, (951.0, y), pen.row, ink);
        p.pop_clip();
        let (cx, cy, a) = (r[0] + r[2] - pen.q(12.0), r[1] + r[3] / 2.0, pen.q(4.5));
        p.path(
            &[
                PathSeg::M(cx - a, cy - a / 2.0),
                PathSeg::L(cx + a, cy - a / 2.0),
                PathSeg::L(cx, cy + a / 2.0),
                PathSeg::Z,
            ],
            Some(if on { MUTED } else { DIM }),
            None,
        );
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor_form8::Val;
    use crate::reader_tests::Fixed;
    use crate::Input;

    fn window() -> ReaderWindow {
        let bytes = crate::reader_tests::pdf(3);
        let doc = bo_pdfread::PdfDocument::open(bytes, bo_pdfread::standard_fonts());
        let mut w = ReaderWindow::new("en-US");
        w.handle(Input::Scale(1.25), &Fixed);
        let (width, height) = (1500.0, 1102.0);
        w.handle(Input::Resize { width, height }, &Fixed);
        w.open(doc.expect("pdf"), "test.pdf", None);
        w
    }

    #[test]
    fn a_custom_entry_is_added_and_undone() {
        let mut w = window();
        assert!(w.file27_command("f27.custom"));
        let f = w.form25().expect("dialog");
        f.set("name", Val::Text("Project Code".into()));
        f.set("value", Val::Text("A-7".into()));
        w.custom_ok28();
        assert!(!w.dialog_open25());
        let doc = |w: &ReaderWindow| w.view().expect("view").doc().custom_info();
        let want = [("ProjectCode".to_owned(), "A-7".to_owned())];
        assert_eq!(doc(&w), want);
        w.run_command("edit.undo", &Fixed);
        assert_eq!(doc(&w).len(), 0);
    }

    #[test]
    fn language_and_binding_are_chosen_from_their_lists() {
        let mut w = window();
        w.file27_command("f27.adv.lang");
        assert_eq!(w.props28.open, Some("lang"));
        w.file27_command("f27.adv.lang.2");
        assert_eq!(w.props28.open, None);
        w.file27_command("f27.adv.binding.1");
        let set = w.view().expect("view").doc().print_presets();
        assert_eq!((set.language.as_str(), set.binding), (LANGS[2], 1));
        // The same again is no change.
        let n = w.view().expect("view").doc().edit_count();
        w.file27_command("f27.adv.binding.1");
        assert_eq!(w.view().expect("view").doc().edit_count(), n);
        w.file27_command("f27.font0");
        assert_eq!(w.props28.folded, [0]);
        w.file27_command("f27.font0");
        assert_eq!(w.props28.folded.len(), 0);
    }
}
