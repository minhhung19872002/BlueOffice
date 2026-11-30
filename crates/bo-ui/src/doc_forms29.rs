//! Dialogs of BlueDoc round 29 (docs/ui/REPORT.md "Vòng 29") laid out after the reference
//! word processor's at 125 % (reference pixels without the 8 px invisible frame): Review ›
//! Word Count (294 × 281: Statistics — Pages, Words, Characters without / with spaces,
//! Paragraphs, Lines — right-aligned numbers, "Include textboxes, footnotes and endnotes",
//! Close). A child module of `doc_forms`.
use super::{DocForm, DocFormKind, FormContext, Kind};
use crate::strings::Strings;

fn t(s: &Strings, key: &str, fallback: &str) -> String {
    let v = s.get(key);
    if v == key {
        fallback.to_owned()
    } else {
        v.to_owned()
    }
}

/// Which dialogs this module builds.
pub(super) fn handles(kind: DocFormKind) -> bool {
    matches!(kind, DocFormKind::WordCount29 | DocFormKind::NewLabel29)
}

/// Statistic rows: label id, value id, key, English.
const ROWS: [(&str, &str, &str, &str); 6] = [
    ("wcPagesL", "wcPages", "doc29.wcPages", "Pages"),
    ("wcWordsL", "wcWords", "doc29.wcWords", "Words"),
    (
        "wcCharsL",
        "wcChars",
        "doc29.wcChars",
        "Characters (no spaces)",
    ),
    (
        "wcSpacesL",
        "wcSpaces",
        "doc29.wcCharsSpaces",
        "Characters (with spaces)",
    ),
    ("wcParasL", "wcParas", "doc29.wcParas", "Paragraphs"),
    ("wcLinesL", "wcLines", "doc29.wcLines", "Lines"),
];

/// Word Count. `c.extra["r29"]["wc"]` holds `{"pages","lines","with":[words, chars,
/// charsSpaces, paras],"without":[…]}` (with / without text boxes and notes).
pub(super) fn open(kind: DocFormKind, s: &Strings, c: &FormContext) -> DocForm {
    let tr = |k: &str, f: &str| t(s, k, f);
    let mut f = DocForm::new(
        kind,
        &tr("doc29.wcTitle", "Word Count"),
        (294.0, 281.0),
        vec![],
    );
    f.group(
        "wcStats",
        [10.0, 48.0, 274.0, 18.0],
        &tr("doc29.wcStatistics", "Statistics:"),
    );
    for (i, (lid, vid, key, en)) in ROWS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = 73.0 + 21.0 * i as f32;
        f.label(lid, [24.0, y, 200.0, 18.0], &tr(key, en));
        let _ = vid;
    }
    // The numbers, right-aligned (digits of the dialog font are tabular).
    f.canvas("wcNums", [160.0, 73.0, 108.0, 126.0]);
    f.check(
        "wcNotes",
        [10.0, 205.0, 280.0, 20.0],
        &tr(
            "doc29.wcInclude",
            "Include textboxes, footnotes and endnotes",
        ),
        true,
    );
    f.form.set_access("wcNotes", 19);
    f.button(
        "cancel",
        [172.0, 242.0, 110.0, 27.0],
        &tr("docR3.close", "Close"),
        true,
    );
    f.words = vec![("wc".into(), c.extra["r29"]["wc"].to_string())];
    f.r29_wc_fill();
    f
}

impl DocForm {
    /// Show the counts for the check box's choice.
    fn r29_wc_fill(&mut self) {
        let v: serde_json::Value = self
            .words
            .iter()
            .find(|w| w.0 == "wc")
            .and_then(|w| serde_json::from_str(&w.1).ok())
            .unwrap_or_default();
        let set = if self.on("wcNotes") {
            "with"
        } else {
            "without"
        };
        let n = |i: usize| v[set][i].as_u64().unwrap_or(0).to_string();
        let vals = [
            v["pages"].as_u64().unwrap_or(1).to_string(),
            n(0),
            n(1),
            n(2),
            n(3),
            v["lines"].as_u64().unwrap_or(0).to_string(),
        ];
        self.preview = vals.to_vec();
    }

    /// A control of a round-29 dialog changed.
    pub(super) fn r29d_changed(&mut self, id: &str) {
        if self.kind == DocFormKind::WordCount29 && id == "wcNotes" {
            self.r29_wc_fill();
        }
    }
}

/// The right-aligned numbers of Word Count.
pub(super) fn paint_canvas(
    f: &DocForm,
    id: &str,
    r: [f32; 4],
    p: &mut dyn crate::Painter,
    font: &crate::Font,
) -> bool {
    if !handles(f.kind) || id != "wcNums" {
        return false;
    }
    let k = r[3] / 126.0;
    let line = font.size * 1.33;
    for (i, v) in f.preview.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = r[1] + (21.0 * i as f32) * k + (18.0 * k - line) / 2.0;
        #[allow(clippy::cast_precision_loss)]
        let w = v.chars().count() as f32 * font.size * 0.553;
        p.text_font(
            v,
            (r[0] + r[2] - w).round(),
            y.round(),
            font,
            bo_render::Rgba(0, 0, 0, 255),
        );
    }
    true
}

/// Round 29 adjustments of older dialogs after the reference's captures (`doc29/refdlg-*`):
/// Insert Table is 299 × 348 with the Fixed column width box, Remember dimensions works and
/// the reference's access keys; the keyboard starts in Number of columns, its text selected.
pub(super) fn adjust(f: &mut DocForm, s: &Strings, c: &FormContext) {
    if f.kind == DocFormKind::Caption {
        // New Label… works (round 29); Delete Label for labels of one's own.
        f.form.enable("newLabel", true);
    }
    if f.kind != DocFormKind::InsertTable {
        return;
    }
    let tr = |k: &str, fb: &str| t(s, k, fb);
    f.form.size = (299.0, 348.0);
    for (id, r) in [
        ("sizeG", [10.0, 48.0, 279.0, 18.0]),
        ("colsL", [24.0, 79.0, 150.0, 18.0]),
        ("cols", [178.0, 74.0, 110.0, 25.0]),
        ("rowsL", [24.0, 109.0, 150.0, 18.0]),
        ("rows", [178.0, 104.0, 110.0, 25.0]),
        ("fitG", [10.0, 140.0, 279.0, 18.0]),
        ("fixed", [24.0, 167.0, 150.0, 22.0]),
        ("contents", [24.0, 198.0, 220.0, 22.0]),
        ("window", [24.0, 228.0, 220.0, 22.0]),
        ("remember", [10.0, 272.0, 285.0, 22.0]),
        ("ok", [49.0, 307.0, 112.0, 29.0]),
        ("cancel", [176.0, 307.0, 112.0, 29.0]),
    ] {
        if let Some(ctl) = f.form.get_mut(id) {
            ctl.rect = r;
        }
    }
    if let Some(r) = f.radios.iter_mut().find(|r| r.id == "fixed") {
        r.label = tr("doc29.fixedWidth", "Fixed column width:");
    }
    f.edit(
        "fixedW",
        [178.0, 166.0, 110.0, 25.0],
        &tr("doc29.auto", "Auto"),
    );
    f.form.enable("remember", true);
    if let Some(d) = c.extra["r29"]["table"].as_array() {
        #[allow(clippy::cast_possible_truncation)]
        let n = |i: usize| {
            d.get(i)
                .and_then(serde_json::Value::as_i64)
                .map(|v| v as i32)
        };
        if let (Some(cols), Some(rows)) = (n(0), n(1)) {
            f.form.set_num("cols", cols);
            f.form.set_num("rows", rows);
            f.form.set_on("remember", true);
        }
    }
    for (id, at) in [("colsL", 10), ("rowsL", 10), ("remember", 14)] {
        f.form.set_access(id, at);
    }
    f.form.focus("cols");
    f.form.select_all("cols");
}

impl DocForm {
    /// Insert Table OK with Remember dimensions: the size is kept for the next tables.
    pub(super) fn r29_table_ok(&mut self) -> Option<super::FormOut> {
        if self.kind != DocFormKind::InsertTable {
            return None;
        }
        let remember = self.on("remember");
        let (cols, rows) = (self.form.num("cols"), self.form.num("rows"));
        let mut out = self.insert_table_ok();
        if let super::FormOut::Run(cmds, _) = &mut out {
            let id = if remember {
                format!("r29.tableDims:{cols}:{rows}")
            } else {
                "r29.tableDims:".to_owned()
            };
            cmds.push(serde_json::json!({ "cmd": "ui.action", "id": id }));
        }
        Some(out)
    }
}
/// Cross-reference types of the reference (label key, English) and what "For which" reads.
const XREF_TYPES: [(&str, &str, &str); 8] = [
    (
        "doc29.xNumbered",
        "Numbered item",
        "For which numbered item:",
    ),
    ("doc29.xHeading", "Heading", "For which heading:"),
    ("doc29.xBookmark", "Bookmark", "For which bookmark:"),
    ("doc29.xFootnote", "Footnote", "For which footnote:"),
    ("doc29.xEndnote", "Endnote", "For which endnote:"),
    ("doc29.xEquation", "Equation", "For which caption:"),
    ("doc29.xFigure", "Figure", "For which caption:"),
    ("doc29.xTable", "Table", "For which caption:"),
];

/// Cross-reference after the reference: the eight reference types (Heading first chosen,
/// as it opened here), "Insert reference to" for each, Separate numbers with (unavailable
/// as there), Insert unavailable until a target is chosen, Cancel.
/// `c.extra["r29"]["headings"]`: `[[paragraph id, text], …]`.
pub(super) fn adjust_xref(f: &mut DocForm, s: &Strings, c: &FormContext) {
    if f.kind != DocFormKind::CrossRef {
        return;
    }
    let tr = |k: &str, fb: &str| t(s, k, fb);
    let items: Vec<String> = XREF_TYPES.iter().map(|(k, en, _)| tr(k, en)).collect();
    f.form.set_items("type", items, Some(1));
    f.check(
        "sepNum",
        [10.0, 131.0, 170.0, 18.0],
        &tr("doc29.xSeparate", "Separate numbers with"),
        false,
    );
    f.edit("sepWith", [184.0, 126.0, 44.0, 24.0], "");
    f.form.enable("sepNum", false);
    f.form.enable("sepWith", false);
    if let Some(Kind::Button { label, .. }) = f.form.get_mut("cancel").map(|c| &mut c.kind) {
        *label = tr("common.cancel", "Cancel");
    }
    // All targets: bookmarks and captions (`c.targets`), headings.
    let mut all: Vec<(String, String, String)> = c
        .targets
        .iter()
        .map(|(id, label)| {
            let kind = if id.starts_with("caption:") || id.starts_with("_Ref") {
                label.split_whitespace().next().unwrap_or("").to_owned()
            } else {
                "Bookmark".to_owned()
            };
            (kind, id.clone(), label.clone())
        })
        .collect();
    if let Some(h) = c.extra["r29"]["headings"].as_array() {
        for v in h {
            if let (Some(p), Some(text)) = (v[0].as_u64(), v[1].as_str()) {
                all.push(("Heading".into(), format!("caption:{p}"), text.to_owned()));
            }
        }
    }
    // Open on Heading, else on the first type that has targets.
    let first = [1usize, 2, 6, 7, 5, 0, 3, 4]
        .into_iter()
        .find(|k| all.iter().any(|(kind, ..)| kind == XREF_TYPES[*k].1))
        .unwrap_or(1);
    f.form.set_sel("type", Some(first));
    f.r29_xref = all;
    for (id, at) in [("typeL", 10), ("toL", 7), ("hyperlink", 10), ("forL", 4)] {
        f.form.set_access(id, at);
    }
    f.r29_xref_changed("type");
}

impl DocForm {
    /// The reference type or the target changed.
    pub(super) fn r29_xref_changed(&mut self, id: &str) {
        if id == "list" {
            let any = self.sel("list").is_some();
            self.form.enable("ok", any);
            return;
        }
        let k = self.sel("type").unwrap_or(1).min(XREF_TYPES.len() - 1);
        let (_, en, for_which) = XREF_TYPES[k];
        let rows: Vec<&(String, String, String)> = self
            .r29_xref
            .iter()
            .filter(|(kind, ..)| kind == en)
            .collect();
        self.ids = rows.iter().map(|r| r.1.clone()).collect();
        let labels: Vec<String> = rows.iter().map(|r| r.2.clone()).collect();
        let any = !labels.is_empty();
        self.form.set_items("list", labels, any.then_some(0));
        self.set_label("forL", for_which);
        let to: Vec<String> = match k {
            1 => vec![
                "Heading text",
                "Page number",
                "Heading number",
                "Heading number (no context)",
                "Heading number (full context)",
                "Above/below",
            ],
            2 => vec![
                "Bookmark text",
                "Page number",
                "Paragraph number",
                "Paragraph number (no context)",
                "Paragraph number (full context)",
                "Above/below",
            ],
            0 => vec![
                "Page number",
                "Paragraph number",
                "Paragraph number (no context)",
                "Paragraph number (full context)",
                "Paragraph text",
                "Above/below",
            ],
            3 | 4 => vec![
                "Note number",
                "Page number",
                "Above/below",
                "Note number (formatted)",
            ],
            _ => vec![
                "Entire caption",
                "Only label and number",
                "Only caption text",
                "Page number",
                "Above/below",
            ],
        }
        .into_iter()
        .map(str::to_owned)
        .collect();
        self.form.set_items("to", to, Some(0));
        self.form.enable("ok", any);
    }

    /// "Insert reference to" asks for the page number.
    pub(super) fn r29_xref_page(&self) -> bool {
        self.text("to") == "Page number"
    }
}
/// Access keys read off the reference's Bookmark, Caption, Page Setup and Envelopes and
/// Labels dialogs (round 29): (English label, underlined char index).
const ACCESS: [(&str, usize); 24] = [
    ("Bookmark name:", 0),
    ("Hidden bookmarks", 0),
    ("Add", 0),
    ("Delete", 0),
    ("Go To", 0),
    ("Caption:", 0),
    ("Label:", 0),
    ("Position:", 0),
    ("Exclude label from caption", 0),
    ("New Label...", 0),
    ("Delete Label", 0),
    ("Numbering...", 1),
    ("AutoCaption...", 0),
    ("Top:", 0),
    ("Bottom:", 0),
    ("Gutter:", 0),
    ("Gutter position:", 1),
    ("Multiple pages:", 0),
    ("Delivery address:", 0),
    ("Return address:", 0),
    ("Omit", 1),
    ("Print", 0),
    ("Options...", 0),
    ("Address:", 1),
];

/// Set the round-29 access keys of `f`'s labels that have none yet.
pub(super) fn access(f: &mut DocForm) {
    if !matches!(
        f.kind,
        DocFormKind::Bookmark
            | DocFormKind::Caption
            | DocFormKind::PageSetup
            | DocFormKind::Envelopes
    ) {
        return;
    }
    for (id, label, has) in f.form.labelled() {
        if has {
            continue;
        }
        if let Some((_, at)) = ACCESS.iter().find(|(l, _)| *l == label.trim_end()) {
            if label.chars().nth(*at).is_some() {
                f.form.set_access(id, *at);
            }
        }
    }
}
/// Caption › New Label… (Label box, OK, Cancel; over the kept Caption dialog).
pub(super) fn open_new_label(kind: DocFormKind, s: &Strings) -> DocForm {
    let tr = |k: &str, fb: &str| t(s, k, fb);
    let mut f = DocForm::new(
        kind,
        &tr("doc29.newLabelTitle", "New Label"),
        (326.0, 151.0),
        vec![],
    );
    f.label(
        "nlL",
        [10.0, 48.0, 100.0, 18.0],
        &tr("docR3.label", "Label:"),
    );
    f.form.set_access("nlL", 0);
    f.edit("nl", [10.0, 68.0, 306.0, 26.0], "");
    f.button(
        "ok",
        [77.0, 110.0, 112.0, 28.0],
        &tr("common.ok", "OK"),
        true,
    );
    f.button(
        "cancel",
        [204.0, 110.0, 112.0, 28.0],
        &tr("common.cancel", "Cancel"),
        false,
    );
    f.form.focus("nl");
    f
}

impl DocForm {
    /// Buttons of the round-29 dialogs: Caption › New Label… / Delete Label.
    pub(super) fn r29d_clicked(&mut self, id: &str) -> Option<super::FormOut> {
        match (self.kind, id) {
            (DocFormKind::Caption, "newLabel") => {
                Some(super::FormOut::Stash(DocFormKind::NewLabel29))
            }
            (DocFormKind::Caption, "deleteLabel") => {
                let label = self.text("label");
                if super::CAPTION_LABELS.contains(&label.as_str()) {
                    return Some(super::FormOut::Redraw);
                }
                let items: Vec<String> = match self.form.get("label").map(|c| &c.kind) {
                    Some(Kind::Combo { items, .. }) => {
                        items.iter().filter(|i| **i != label).cloned().collect()
                    }
                    _ => return None,
                };
                self.form.set_items("label", items, Some(0));
                self.r29_caption_label();
                Some(super::FormOut::Redraw)
            }
            _ => None,
        }
    }

    /// New Label OK: the label goes back to the Caption dialog.
    pub(super) fn r29d_ok(&mut self) -> Option<super::FormOut> {
        if self.kind != DocFormKind::NewLabel29 {
            return None;
        }
        let label = self.text("nl").trim().to_owned();
        if label.is_empty() {
            return Some(super::FormOut::Close);
        }
        Some(super::FormOut::Run(
            vec![serde_json::json!({ "cmd": "ui.action", "id": format!("r29.newLabel:{label}") })],
            true,
        ))
    }

    /// A label added by New Label…: chosen, the caption text follows, Delete Label on.
    pub(crate) fn r29_add_caption_label(&mut self, label: &str) {
        if self.kind != DocFormKind::Caption {
            return;
        }
        let mut items: Vec<String> = match self.form.get("label").map(|c| &c.kind) {
            Some(Kind::Combo { items, .. }) => items.clone(),
            _ => return,
        };
        if !items.iter().any(|i| i == label) {
            items.push(label.to_owned());
        }
        let at = items.iter().position(|i| i == label);
        self.form.set_items("label", items, at);
        self.r29_caption_label();
    }

    /// Caption text and Delete Label after the label.
    fn r29_caption_label(&mut self) {
        let label = self.text("label");
        let text = if self.on("exclude") {
            "1".to_owned()
        } else {
            format!("{label} 1")
        };
        self.set_text("caption", &text);
        self.form.enable(
            "deleteLabel",
            !super::CAPTION_LABELS.contains(&label.as_str()),
        );
    }
}
