//! BlueEditor round 29: Options of an index and its four lists — custom properties, XMP fields,
//! words left out and structure tags (laid out as the reference's, measured at 125 %:
//! `docs/ui/REPORT-editor.md` round 29).
use crate::editor_ask29::Dlg29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, combo, edit, group, label, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::pdf_facts29::{Kind29, Wanted29};
use crate::pdf_index28::words;

/// The lists of the Options dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum List29 {
    Props,
    Xmp,
    Stop,
    Tags,
}

/// The options while their dialogs are open.
#[derive(Debug, Default)]
pub(crate) struct Options29 {
    wanted: Wanted29,
    stop: Vec<String>,
    /// The list being changed.
    list: Vec<(String, Kind29)>,
}

/// Button, label and explanation of each list, top to bottom.
const LISTS: [(List29, &str, &str, &str); 4] = [
    (
        List29::Props,
        "props29",
        "pdfRound29.customProps",
        "pdfRound29.customPropsHint",
    ),
    (
        List29::Xmp,
        "xmp29",
        "pdfRound29.xmpFields",
        "pdfRound29.xmpFieldsHint",
    ),
    (
        List29::Stop,
        "stop29",
        "pdfRound29.stopWords",
        "pdfRound29.stopWordsHint",
    ),
    (
        List29::Tags,
        "tags29",
        "pdfRound29.structTags",
        "pdfRound29.structTagsHint",
    ),
];

impl EditorWindow {
    pub(crate) fn index_options29(&mut self) {
        let d = &self.index28.def;
        let (numbers, quiet) = (d.no_numbers, d.quiet);
        self.index28.options = Options29 {
            wanted: d.wanted.clone(),
            stop: d.stop.clone(),
            list: Vec::new(),
        };
        let t = |k: &str| self.t(k);
        let mut c = vec![
            group(String::new(), [21.0, 50.0, 622.0, 383.0]),
            check("numbers", 46.0, 77.0, t("pdfRound28.noNumbers")),
            check("quiet", 46.0, 117.0, t("pdfRound29.noWarning")),
        ];
        for (k, (_, id, name, hint)) in LISTS.into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 202.0 + 57.8 * k as f32;
            c.push(button(id, [46.0, y, 207.0, 40.0], t(name), On::Always));
            c.push(label(269.0, y + 20.0, t(hint)));
        }
        c.push(button(
            "ok",
            [334.0, 450.0, 135.0, 40.0],
            t("pdfReader.ok"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [506.0, 450.0, 135.0, 40.0],
            t("pdfReader.cancel"),
            On::Always,
        ));
        let f = Form::new(t("pdfRound29.optionsTitle"), (661.0, 507.0), c)
            .with("numbers", Val::Pick(usize::from(numbers)))
            .with("quiet", Val::Pick(usize::from(quiet)));
        self.form8.push((f, FormWhat::D29(Dlg29::IndexOptions)));
    }

    /// Buttons of the Options dialog that open a list; false for others.
    pub(crate) fn index_list_button29(&mut self, id: &str) -> bool {
        let Some((what, ..)) = LISTS.iter().find(|l| l.1 == id) else {
            return false;
        };
        let o = &mut self.index28.options;
        let plain = |v: &[String]| v.iter().map(|s| (s.clone(), Kind29::Text)).collect();
        o.list = match what {
            List29::Props => o.wanted.props.clone(),
            List29::Xmp => plain(&o.wanted.xmp),
            List29::Stop => plain(&o.stop),
            List29::Tags => plain(&o.wanted.tags),
        };
        let title = match what {
            List29::Props => "pdfRound29.customPropsTitle",
            List29::Xmp => "pdfRound29.xmpFieldsTitle",
            List29::Stop => "pdfRound29.stopWordsTitle",
            List29::Tags => "pdfRound29.structTagsTitle",
        };
        let size = if *what == List29::Props {
            (515.0, 450.0)
        } else {
            (492.0, 420.0)
        };
        let f = Form::new(self.t(title), size, Vec::new());
        self.form8.push((f, FormWhat::D29(Dlg29::IndexList(*what))));
        self.index_list_fill29(0);
        if let Some((f, _)) = self.form8.last_mut() {
            f.focus = f
                .ctls
                .iter()
                .position(|c| matches!(c, Ctl::Edit { id: "name", .. }));
        }
        true
    }

    fn index_list_fill29(&mut self, choose: usize) {
        let Some((f, FormWhat::D29(Dlg29::IndexList(what)))) = self.form8.last() else {
            return;
        };
        let what = *what;
        let t = |k: &str| self.t(k);
        let kinds = ["pdfRound29.kText", "pdfRound29.kNumber", "pdfRound29.kDate"].map(t);
        let (w, h) = f.size;
        let list = &self.index28.options.list;
        let sel = choose.min(list.len());
        let props = what == List29::Props;
        let hint = LISTS.iter().find(|l| l.0 == what).map_or("", |l| l.3);
        let items = list
            .iter()
            .map(|(n, k)| {
                if props {
                    format!("{n}  ({})", kinds[k.place()])
                } else {
                    n.clone()
                }
            })
            .collect();
        let name = match what {
            List29::Props => "pdfRound29.propName",
            List29::Xmp => "pdfRound29.xmpName",
            List29::Stop => "pdfRound29.wordName",
            List29::Tags => "pdfRound29.tagName",
        };
        // Measured: the custom properties have name and type side by side with their labels
        // above, the other lists their label at the left.
        let right = w - 140.0;
        let (line, y, first, drop) = if props {
            (61.0, 128.0, 177.0, 251.0)
        } else {
            (68.0, 106.0, 157.0, 226.0)
        };
        let mut c = vec![label(21.0, line, t(hint))];
        if props {
            c.push(label(21.0, 106.0, t(name)));
            c.push(edit("name", [21.0, 127.0, 220.0, 35.0], On::Always));
            c.push(label(259.0, 106.0, t("pdfRound29.propType")));
            c.push(combo(
                "kind",
                [259.0, 132.0, 95.0, 28.0],
                kinds.to_vec(),
                On::Always,
            ));
        } else {
            c.push(label(34.0, 121.0, t(name)));
            c.push(edit("name", [134.0, 105.0, 197.0, 35.0], On::Always));
        }
        c.push(button(
            "add29",
            [right, y, 118.0, 38.0],
            t("pdfRound28.add"),
            On::Always,
        ));
        c.push(Ctl::ListBox {
            id: "list29",
            r: [21.0, first, right - 43.0, if props { 188.0 } else { 180.0 }],
            items,
            on: On::Always,
        });
        c.push(button(
            "drop29",
            [right, drop, 118.0, 38.0],
            t("pdfRound28.remove"),
            if sel > 0 { On::Always } else { On::Never },
        ));
        for (id, key, x) in [
            ("ok", "pdfReader.ok", w - 280.0),
            ("cancel", "pdfReader.cancel", w - 140.0),
        ] {
            c.push(button(id, [x, h - 60.0, 118.0, 38.0], t(key), On::Always));
        }
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = c;
            f.default = "ok";
            f.white = true;
            f.set("list29", Val::Pick(sel));
        }
    }

    /// The chosen row changed.
    pub(crate) fn index_list_refill29(&mut self) {
        if let Some((f, FormWhat::D29(Dlg29::IndexList(_)))) = self.form8.last() {
            let k = f.pick("list29");
            self.index_list_fill29(k);
        }
    }

    /// Add and Remove of a list; false for other buttons.
    pub(crate) fn index_list_edit29(&mut self, id: &str, what: List29) -> bool {
        let Some((f, _)) = self.form8.last_mut() else {
            return false;
        };
        let list = &mut self.index28.options.list;
        let mut choose = f.pick("list29");
        match id {
            "add29" => {
                let kind = Kind29::at(f.pick("kind"));
                let typed = f.text("name");
                let names = if what == List29::Stop {
                    words(&typed)
                } else {
                    vec![typed.trim().to_owned()]
                };
                for n in names.into_iter().filter(|n| !n.is_empty()) {
                    match list.iter_mut().find(|l| l.0 == n) {
                        Some(l) => l.1 = kind,
                        None => list.push((n, kind)),
                    }
                }
                f.set("name", Val::Text(String::new()));
                choose = 0;
            }
            "drop29" => {
                if choose > 0 && choose <= list.len() {
                    list.remove(choose - 1);
                }
            }
            _ => return false,
        }
        self.index_list_fill29(choose);
        true
    }

    /// OK of a list.
    pub(crate) fn index_list_ok29(&mut self, what: List29) {
        let o = &mut self.index28.options;
        let list = std::mem::take(&mut o.list);
        let names = || list.iter().map(|l| l.0.clone()).collect();
        match what {
            List29::Xmp => o.wanted.xmp = names(),
            List29::Stop => o.stop = names(),
            List29::Tags => o.wanted.tags = names(),
            List29::Props => o.wanted.props = list,
        }
    }

    /// OK of Options.
    pub(crate) fn index_options_ok29(&mut self, f: &Form) {
        let o = std::mem::take(&mut self.index28.options);
        let d = &mut self.index28.def;
        d.no_numbers = f.pick("numbers") == 1;
        d.quiet = f.pick("quiet") == 1;
        d.stop = o.stop;
        d.wanted = o.wanted;
    }
}
