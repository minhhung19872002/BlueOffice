//! Dialogs of BlueDoc round 28 (docs/ui/REPORT.md "Vòng 28"): Layout › Columns › More
//! Columns… — the reference's Columns dialog (572 × 444 px at 125 %): Presets (One, Two,
//! Three, Left, Right), Number of columns, Line between, Width and spacing of the first three
//! columns, Equal column width, Preview, Apply to (Whole document, This section, This point
//! forward) and Start new column; OK sets ECMA-376 Part 1, §17.6.4 cols (`w:num`, `w:space`,
//! `w:sep`, §17.6.3 `w:col` widths when unequal). Preset pictures are BlueOffice's own
//! drawings. A child module of `doc_forms`.
use super::{DocForm, DocFormKind, FormContext, FormOut};
use crate::strings::Strings;
use bo_render::Rgba;
use serde_json::json;

fn t(s: &Strings, key: &str, fallback: &str) -> String {
    let v = s.get(key);
    if v == key {
        fallback.to_owned()
    } else {
        v.to_owned()
    }
}

/// Which round-28 dialog `kind` is.
pub(super) fn handles(kind: DocFormKind) -> bool {
    matches!(kind, DocFormKind::Columns28)
}

/// Presets: canvas id, label key, English.
const PRESETS: [(&str, &str, &str); 5] = [
    ("cpOne", "doc28.colOne", "One"),
    ("cpTwo", "doc28.colTwo", "Two"),
    ("cpThree", "doc28.colThree", "Three"),
    ("cpLeft", "doc28.colLeft", "Left"),
    ("cpRight", "doc28.colRight", "Right"),
];
/// Rows of Width and spacing: (column number box, width, spacing).
const ROWS: [(&str, &str, &str); 3] = [
    ("cn1", "cw1", "cs1"),
    ("cn2", "cw2", "cs2"),
    ("cn3", "cw3", "cs3"),
];

/// Twips as the dialog shows them (inches, `"`, or centimetres).
fn fmt(tw: i32, inches: bool) -> String {
    let v = if inches {
        f64::from(tw) / 1440.0
    } else {
        f64::from(tw) / 1440.0 * 2.54
    };
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
    if inches {
        format!("{s}\"")
    } else {
        format!("{s} cm")
    }
}

/// A typed length back in twips.
fn parse(s: &str, inches: bool) -> Option<i32> {
    let t = s.trim().trim_end_matches('"').trim_end_matches("cm").trim();
    let v: f64 = t.replace(',', ".").parse().ok()?;
    let tw = if inches || s.contains('"') {
        v * 1440.0
    } else {
        v / 2.54 * 1440.0
    };
    #[allow(clippy::cast_possible_truncation)]
    Some(tw.round() as i32)
}

pub(super) fn open(kind: DocFormKind, s: &Strings, c: &FormContext) -> DocForm {
    let tr = |k: &str, f: &str| t(s, k, f);
    let sec = &c.extra["r13"]["section"];
    #[allow(clippy::cast_possible_truncation)]
    let num = |v: &serde_json::Value, d: i64| v.as_i64().unwrap_or(d) as i32;
    let text_w = (num(&sec["width"], 12_240)
        - num(&sec["marginLeft"], 1440)
        - num(&sec["marginRight"], 1440))
    .max(1440);
    let count = num(&sec["count"], 1).clamp(1, 45);
    let space = num(&sec["colSpace"], 720);
    let widths: Vec<(i32, i32)> = sec["colWidths"]
        .as_array()
        .map(|a| a.iter().map(|w| (num(&w[0], 0), num(&w[1], 0))).collect())
        .unwrap_or_default();
    let mut f = DocForm::new(
        kind,
        &tr("doc28.colTitle", "Columns"),
        (572.0, 444.0),
        vec![],
    );
    f.group(
        "presetsG",
        [10.0, 48.0, 551.0, 92.0],
        &tr("doc28.colPresets", "Presets"),
    );
    for (i, (id, ..)) in PRESETS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = 54.0 + 107.3 * i as f32;
        f.canvas(id, [x, 70.0, 44.0, 64.0]);
    }
    f.label(
        "countL",
        [10.0, 151.0, 140.0, 18.0],
        &tr("doc28.colCount", "Number of columns:"),
    );
    f.spin("count", [143.0, 147.0, 64.0, 24.0], count, 1, 13);
    f.check(
        "sep",
        [382.0, 149.0, 170.0, 20.0],
        &tr("doc28.colLine", "Line between"),
        sec["colSep"].as_bool() == Some(true),
    );
    f.group(
        "widthG",
        [10.0, 180.0, 361.0, 175.0],
        &tr("doc28.colWidthSpacing", "Width and spacing"),
    );
    f.label(
        "colL",
        [24.0, 205.0, 50.0, 18.0],
        &tr("doc28.colNo", "Col #:"),
    );
    f.label(
        "wL",
        [82.0, 205.0, 100.0, 18.0],
        &tr("doc28.colWidth", "Width:"),
    );
    f.label(
        "sL",
        [207.0, 205.0, 100.0, 18.0],
        &tr("doc28.colSpacing", "Spacing:"),
    );
    for (i, (n, w, sp)) in ROWS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = 225.0 + 30.0 * i as f32;
        f.label(n, [26.0, y + 3.0, 40.0, 18.0], "");
        f.edit(w, [82.0, y, 110.0, 24.0], "");
        f.edit(sp, [207.0, y, 110.0, 24.0], "");
    }
    f.check(
        "equal",
        [24.0, 326.0, 220.0, 20.0],
        &tr("doc28.colEqual", "Equal column width"),
        widths.is_empty(),
    );
    f.group(
        "previewG",
        [381.0, 180.0, 180.0, 175.0],
        &tr("doc28.colPreview", "Preview"),
    );
    f.canvas("colPreview", [417.0, 204.0, 108.0, 140.0]);
    f.label(
        "applyL",
        [10.0, 368.0, 70.0, 18.0],
        &tr("doc28.colApply", "Apply to:"),
    );
    f.combo(
        "apply",
        [75.0, 362.0, 180.0, 26.0],
        vec![
            tr("doc28.applyWhole", "Whole document"),
            tr("doc28.applyForward", "This point forward"),
        ],
        0,
    );
    f.check(
        "newCol",
        [382.0, 366.0, 170.0, 20.0],
        &tr("doc28.colStartNew", "Start new column"),
        false,
    );
    f.form.enable("newCol", false);
    f.button(
        "ok",
        [322.0, 403.0, 112.0, 28.0],
        &tr("common.ok", "OK"),
        true,
    );
    f.button(
        "cancel",
        [449.0, 403.0, 112.0, 28.0],
        &tr("common.cancel", "Cancel"),
        false,
    );
    // text width, spacing, inches.
    #[allow(clippy::cast_precision_loss)]
    {
        f.r28cols = vec![
            text_w as f32,
            space as f32,
            if c.inches { 1.0 } else { 0.0 },
        ];
    }
    f.preview = PRESETS.iter().map(|(_, k, en)| tr(k, en)).collect();
    f.words = widths
        .iter()
        .map(|(w, s)| (w.to_string(), s.to_string()))
        .collect();
    f.r28_fill();
    f
}

/// Round 28 adjustments of older dialogs after the reference's (coordinator review):
/// Index and Tables titles follow the entry point (Index, Table of Contents, Table of
/// Figures, Table of Authorities), TOC Modify… works, a rule between the print and web
/// previews, Show levels from the document's TOC field (§17.16.5.68 `\o`); Borders and
/// Shading opens with the Style list focused (the Color box keeps its grey frame).
pub(super) fn adjust(f: &mut DocForm, s: &Strings, c: &FormContext) {
    let tr = |k: &str, fb: &str| t(s, k, fb);
    match f.kind {
        DocFormKind::Toc => {
            f.set_title(&tr("docR3.tabToc", "Table of Contents"));
            // The reference opens with the keyboard on the Table of Contents tab.
            f.form.focus_tab();
            f.form.enable("modify", true);
            f.form.add(
                "r28sep",
                Some(1),
                [389.0, 88.0, 1.0, 290.0],
                super::Kind::Canvas,
            );
            if let Some(n) = c.extra["r13"]["tocLevels"].as_i64() {
                #[allow(clippy::cast_possible_truncation)]
                f.form.set_num("levels", (n as i32).clamp(1, 9));
            }
        }
        DocFormKind::Index => f.set_title(&tr("docR3.tabIndex", "Index")),
        DocFormKind::Tof => f.set_title(&tr("docR3.tabFigures", "Table of Figures")),
        DocFormKind::Toa => f.set_title(&tr("docR3.tabAuthorities", "Table of Authorities")),
        DocFormKind::BordersShading => f.form.focus("bStyle"),
        _ => {}
    }
}

impl DocForm {
    fn r28_inches(&self) -> bool {
        self.r28cols.get(2).copied().unwrap_or(1.0) > 0.5
    }

    /// Column widths and spaces (twips) for the current count: the stored unequal ones,
    /// else equal columns.
    fn r28_columns(&self) -> Vec<(i32, i32)> {
        #[allow(clippy::cast_possible_truncation)]
        let text_w = self.r28cols.first().copied().unwrap_or(9360.0) as i32;
        #[allow(clippy::cast_possible_truncation)]
        let space = self.r28cols.get(1).copied().unwrap_or(720.0) as i32;
        let n = self.form.num("count").clamp(1, 45);
        let unequal: Vec<(i32, i32)> = self
            .words
            .iter()
            .filter_map(|(w, s)| Some((w.parse().ok()?, s.parse().ok()?)))
            .collect();
        if !self.on("equal") && unequal.len() == usize::try_from(n).unwrap_or(1) {
            return unequal;
        }
        let w = ((text_w - space * (n - 1)) / n).max(720);
        (0..n).map(|_| (w, space)).collect()
    }

    /// Show the widths, enable what applies to the count.
    fn r28_fill(&mut self) {
        let cols = self.r28_columns();
        let inches = self.r28_inches();
        let n = cols.len();
        for (i, (cn, cw, cs)) in ROWS.iter().enumerate() {
            let have = i < n;
            self.set_label(
                cn,
                &if have {
                    format!("{}:", i + 1)
                } else {
                    String::new()
                },
            );
            let (w, s) = cols.get(i).copied().unwrap_or((0, 0));
            self.set_text(cw, &if have { fmt(w, inches) } else { String::new() });
            let last = i + 1 == n;
            self.set_text(
                cs,
                &if have && !last {
                    fmt(s, inches)
                } else {
                    String::new()
                },
            );
            let equal = self.on("equal");
            self.form.enable(cw, have && (i == 0 || !equal));
            self.form.enable(cs, have && !last && (i == 0 || !equal));
        }
        self.form.enable("sep", n > 1);
        self.form.enable("equal", n > 1);
    }

    /// Store the typed widths as unequal columns.
    fn r28_read_rows(&mut self) {
        let inches = self.r28_inches();
        let mut cols = self.r28_columns();
        let total_w = self.r28cols.first().copied().unwrap_or(9360.0);
        for (i, (_, cw, cs)) in ROWS.iter().enumerate() {
            if let Some(c) = cols.get_mut(i) {
                if let Some(w) = parse(&self.text(cw), inches) {
                    c.0 = w.max(720);
                }
                if let Some(s) = parse(&self.text(cs), inches) {
                    c.1 = s.max(0);
                }
            }
        }
        if self.on("equal") {
            // Equal columns: the first width decides the spacing.
            if let Some(&(w, _)) = cols.first() {
                let n = i32::try_from(cols.len()).unwrap_or(1);
                #[allow(clippy::cast_possible_truncation)]
                let total = total_w as i32;
                if n > 1 {
                    #[allow(clippy::cast_precision_loss)]
                    let space = ((total - w * n) / (n - 1)).max(0) as f32;
                    if let Some(s) = self.r28cols.get_mut(1) {
                        *s = space;
                    }
                }
            }
            self.words.clear();
        } else {
            self.words = cols
                .iter()
                .map(|(w, s)| (w.to_string(), s.to_string()))
                .collect();
        }
    }

    /// A preset tile clicked (tests).
    #[cfg(test)]
    pub(crate) fn click_canvas_for_test(&mut self, id: &str) {
        self.r28_canvas(id);
    }

    /// A preset tile (`cp…`) was clicked.
    pub(super) fn r28_canvas(&mut self, id: &str) -> bool {
        if !handles(self.kind) || !id.starts_with("cp") {
            return false;
        }
        #[allow(clippy::cast_possible_truncation)]
        let text_w = self.r28cols.first().copied().unwrap_or(9360.0) as i32;
        let (n, unequal) = match id {
            "cpTwo" => (2, None),
            "cpThree" => (3, None),
            // Left / Right: a narrow column (just under a third) and a wide one, 0.5" apart.
            "cpLeft" | "cpRight" => {
                let narrow = (text_w - 720) * 30 / 100;
                let wide = text_w - 720 - narrow;
                Some(if id == "cpLeft" {
                    vec![(narrow, 720), (wide, 0)]
                } else {
                    vec![(wide, 720), (narrow, 0)]
                })
                .map(|v| (2, Some(v)))
                .unwrap_or((2, None))
            }
            _ => (1, None),
        };
        self.form.set_num("count", n);
        if let Some(s) = self.r28cols.get_mut(1) {
            *s = 720.0;
        }
        match unequal {
            Some(v) => {
                self.set_on("equal", false);
                self.words = v
                    .iter()
                    .map(|(w, s)| (w.to_string(), s.to_string()))
                    .collect();
            }
            None => {
                self.set_on("equal", true);
                self.words.clear();
            }
        }
        self.r28_fill();
        true
    }

    /// Dependent controls follow a change.
    pub(super) fn r28_changed(&mut self, id: &str) {
        match id {
            "count" => {
                self.words.clear();
                if self.form.num("count") > 1 && !self.on("equal") {
                    self.set_on("equal", true);
                }
                self.r28_fill();
            }
            "equal" => {
                if self.on("equal") {
                    self.words.clear();
                } else {
                    self.words = self
                        .r28_columns()
                        .iter()
                        .map(|(w, s)| (w.to_string(), s.to_string()))
                        .collect();
                }
                self.r28_fill();
            }
            "cw1" | "cw2" | "cw3" | "cs1" | "cs2" | "cs3" => self.r28_read_rows(),
            _ => {}
        }
    }

    /// Buttons of the round-28 dialogs.
    pub(super) fn r28_clicked(&mut self, id: &str) -> Option<FormOut> {
        // Table of Contents › Modify…: the TOC 1 style, as the reference's Style dialog.
        if self.kind == DocFormKind::Toc && id == "modify" {
            return Some(FormOut::Run(
                vec![json!({ "cmd": "ui.action", "id": "styles.modify:TOC1" })],
                true,
            ));
        }
        if !handles(self.kind) {
            return None;
        }
        Some(FormOut::Redraw)
    }

    /// OK: the columns of the section (or document, or from the caret on).
    pub(super) fn r28_ok(&mut self) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        self.r28_read_rows();
        let cols = self.r28_columns();
        let n = cols.len();
        #[allow(clippy::cast_possible_truncation)]
        let space = self.r28cols.get(1).copied().unwrap_or(720.0) as i32;
        let widths: Vec<serde_json::Value> = if self.on("equal") || n < 2 {
            Vec::new()
        } else {
            cols.iter()
                .map(|(w, s)| json!({ "width": w, "space": s }))
                .collect()
        };
        let scope = if self.sel("apply") == Some(1) {
            "forward"
        } else {
            "document"
        };
        Some(FormOut::Run(
            vec![json!({
                "cmd": "setColumns",
                "columns": {
                    "count": n, "space": space, "separator": self.on("sep") && n > 1,
                    "widths": widths,
                },
                "scope": scope,
            })],
            true,
        ))
    }
}

/// Lines of a page drawn in `cols` columns (fractions of the width) within `r`.
fn page(p: &mut dyn crate::Painter, r: [f32; 4], cols: &[(f32, f32)], sep: bool, k: f32) {
    let [x, y, w, h] = r;
    p.fill_rect(x, y, w, h, Rgba(0x40, 0x40, 0x40, 255));
    p.fill_rect(
        x + 1.0,
        y + 1.0,
        w - 2.0,
        h - 2.0,
        Rgba(0xFF, 0xFF, 0xFF, 255),
    );
    let pad = (5.0 * k).round();
    let (ix, iw) = (x + pad, w - 2.0 * pad);
    let ink = Rgba(0x26, 0x26, 0x26, 255);
    let step = (3.0 * k).round().max(2.0);
    let mut at = 0.0;
    for (i, (cw, gap)) in cols.iter().enumerate() {
        let cx = ix + at * iw;
        let mut ly = y + pad;
        while ly < y + h - pad {
            p.fill_rect(cx, ly, (cw * iw).max(1.0), 1.0, ink);
            ly += step;
        }
        at += cw;
        if sep && i + 1 < cols.len() {
            let sx = ix + (at + gap / 2.0) * iw;
            p.fill_rect(sx.round(), y + pad, 1.0, h - 2.0 * pad, ink);
        }
        at += gap;
    }
}

/// The preset tiles and the preview.
pub(super) fn paint_canvas(
    f: &DocForm,
    id: &str,
    r: [f32; 4],
    p: &mut dyn crate::Painter,
    font: &crate::Font,
) -> bool {
    if id == "r28sep" {
        p.fill_rect(r[0], r[1], 1.0, r[3], Rgba(0xA0, 0xA0, 0xA0, 255));
        return true;
    }
    if !handles(f.kind) {
        return false;
    }
    let k = font.size / 13.5;
    let ink = Rgba(0x26, 0x26, 0x26, 255);
    if let Some(i) = PRESETS.iter().position(|(pid, ..)| *pid == id) {
        let cols: Vec<(f32, f32)> = match i {
            1 => vec![(0.45, 0.1), (0.45, 0.0)],
            2 => vec![(0.27, 0.095), (0.27, 0.095), (0.27, 0.0)],
            3 => vec![(0.3, 0.1), (0.6, 0.0)],
            4 => vec![(0.6, 0.1), (0.3, 0.0)],
            _ => vec![(1.0, 0.0)],
        };
        let cur = f.form.num("count");
        let unequal: Vec<i64> = f.words.iter().filter_map(|(w, _)| w.parse().ok()).collect();
        let chosen = match i {
            0 => cur == 1,
            1 => cur == 2 && unequal.is_empty(),
            2 => cur == 3 && unequal.is_empty(),
            3 => cur == 2 && unequal.len() == 2 && unequal[0] < unequal[1],
            _ => cur == 2 && unequal.len() == 2 && unequal[0] > unequal[1],
        };
        let tile = [r[0] + 3.0 * k, r[1], 38.0 * k, 40.0 * k];
        if chosen {
            let blue = Rgba(0x00, 0x5F, 0xB8, 255);
            p.fill_rect(
                tile[0] - 3.0 * k,
                tile[1] - 3.0 * k,
                tile[2] + 6.0 * k,
                tile[3] + 6.0 * k,
                blue,
            );
            p.fill_rect(
                tile[0] - 1.0 * k,
                tile[1] - 1.0 * k,
                tile[2] + 2.0 * k,
                tile[3] + 2.0 * k,
                Rgba(0xFF, 0xFF, 0xFF, 255),
            );
        }
        page(p, tile, &cols, false, k * 0.8);
        let (_, key, en) = PRESETS[i];
        let label = {
            let s = f.preview.get(i).cloned().unwrap_or_default();
            if s.is_empty() {
                en.to_owned()
            } else {
                s
            }
        };
        let _ = key;
        let tw = label.chars().count() as f32 * font.size * 0.5;
        p.text_font(
            &label,
            r[0] + r[2] / 2.0 - tw / 2.0,
            r[1] + 44.0 * k,
            font,
            ink,
        );
        return true;
    }
    if id == "colPreview" {
        #[allow(clippy::cast_precision_loss)]
        let total = f.r28cols.first().copied().unwrap_or(9360.0).max(1.0);
        let cols: Vec<(f32, f32)> = f
            .r28_columns()
            .iter()
            .enumerate()
            .map(|(i, (w, s))| {
                #[allow(clippy::cast_precision_loss)]
                let w = *w as f32 / total;
                #[allow(clippy::cast_precision_loss)]
                let s = if i + 1 == f.r28_columns().len() {
                    0.0
                } else {
                    *s as f32 / total
                };
                (w, s)
            })
            .collect();
        page(p, r, &cols, f.on("sep"), k);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_round_trip() {
        assert_eq!(fmt(9360, true), "6.5\"");
        assert_eq!(parse("6.5\"", true), Some(9360));
        assert_eq!(parse("2,54 cm", false), Some(1440));
    }
}
