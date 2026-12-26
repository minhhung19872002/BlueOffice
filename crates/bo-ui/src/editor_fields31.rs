//! Field Properties, round 31: values of the file that the dialog's lists do not have (its own
//! font, a size of 11.5, another currency or date format) join the lists instead of turning into
//! the nearest entry; what is not changed is handed back exactly as the file has it; export
//! values and the default of each choice; mark style and unison of buttons; layout, highlight,
//! captions and picture of push buttons.
use crate::editor_dlg8::FormWhat;
use crate::editor_fields11::{raw_form11, CURRENCIES, SIZES};
use crate::editor_form8::{button, check, combo, edit, label_on, rlabel, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::ReaderRequest;
use bo_pdfread::{
    FieldActionKind, FieldFormat, FieldKind, FieldProps, FormField, NewImage, DATE_FORMATS,
    FIELD_FONTS,
};

/// Values of the edited field that the lists do not offer.
#[derive(Debug, Clone, Default)]
pub(crate) struct Odd31 {
    size: Option<f32>,
    font: Option<String>,
    currency: Option<String>,
    date: Option<String>,
}

impl Odd31 {
    pub(crate) fn of(p: &FieldProps) -> Self {
        let known_size = SIZES.iter().any(|s| (s - p.font_size).abs() < 0.01);
        let known_font = FIELD_FONTS.iter().any(|x| x.0 == p.font);
        let mut o = Self {
            size: (!known_size).then_some(p.font_size),
            font: (!known_font).then(|| p.font.clone()),
            ..Self::default()
        };
        match &p.format {
            FieldFormat::Number { currency, .. } if !CURRENCIES.contains(&currency.as_str()) => {
                o.currency = Some(currency.clone());
            }
            FieldFormat::Date(d) if !DATE_FORMATS.contains(&d.as_str()) => {
                o.date = Some(d.clone());
            }
            _ => {}
        }
        o
    }

    pub(crate) fn sizes(&self) -> Vec<f32> {
        SIZES.into_iter().chain(self.size).collect()
    }

    pub(crate) fn fonts(&self) -> Vec<String> {
        let own = self.font.clone();
        let list = FIELD_FONTS.iter().map(|x| x.0.to_owned());
        list.chain(own).collect()
    }

    pub(crate) fn currencies(&self) -> Vec<String> {
        let list = CURRENCIES.iter().map(|x| (*x).to_owned());
        list.chain(self.currency.clone()).collect()
    }

    pub(crate) fn dates(&self) -> Vec<String> {
        let list = DATE_FORMATS.iter().map(|x| (*x).to_owned());
        list.chain(self.date.clone()).collect()
    }
}

/// The picture chosen in the open dialog.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Picture31 {
    /// As the field has it.
    #[default]
    Kept,
    Removed,
    Chosen(Vec<u8>),
}

const MARK_KEYS: [&str; 6] = [
    "pdfEditor11.markCheck",
    "pdfEditor11.markCircle",
    "pdfEditor11.markCross",
    "pdfEditor11.markDiamond",
    "pdfEditor11.markSquare",
    "pdfEditor11.markStar",
];

const LAYOUT_KEYS: [&str; 7] = [
    "pdfEditor11.layoutCaption",
    "pdfEditor11.layoutPicture",
    "pdfEditor11.layoutBelow",
    "pdfEditor11.layoutAbove",
    "pdfEditor11.layoutRight",
    "pdfEditor11.layoutLeft",
    "pdfEditor11.layoutOver",
];

const LIGHT_KEYS: [&str; 4] = [
    "pdfEditor11.lightNone",
    "pdfEditor11.lightInvert",
    "pdfEditor11.lightOutline",
    "pdfEditor11.lightPush",
];

/// The entries of a hidden list value.
fn lines(f: &Form, id: &'static str) -> Vec<String> {
    let text = f.text(id);
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n').map(str::to_owned).collect()
}

/// The choices of the dialog: (shown, export value), empty texts left out.
pub(crate) fn choices31(f: &Form) -> Vec<(String, String)> {
    let exports = lines(f, "expList");
    lines(f, "optList")
        .into_iter()
        .enumerate()
        .map(|(i, o)| {
            let e = exports.get(i).filter(|e| !e.is_empty()).cloned();
            let e = e.unwrap_or_else(|| o.clone());
            (o, e)
        })
        .filter(|(o, _)| !o.is_empty())
        .collect()
}

fn keep_choices(f: &mut Form, list: &[(String, String)]) {
    let join = |v: Vec<&str>| Val::Text(v.join("\n"));
    let shown = list.iter().map(|c| c.0.as_str()).collect();
    let exports = list.iter().map(|c| c.1.as_str()).collect();
    f.set("optList", join(shown));
    f.set("expList", join(exports));
}

/// The dialog's values of this round.
pub(crate) fn fill31(f: &mut Form, p: &FieldProps, kind: FieldKind) {
    let pick = |v: u8| Val::Pick(usize::from(v));
    f.set("expList", Val::Text(p.exports.join("\n")));
    if matches!(kind, FieldKind::Combo | FieldKind::List) {
        // The box beside the item is for a new one.
        f.set("export", Val::Text(String::new()));
    }
    f.set("mark", pick(p.mark));
    f.set("unison", pick(u8::from(p.unison)));
    f.set("layout", pick(p.layout));
    f.set("light", pick(p.highlight));
    f.set("capDown", Val::Text(p.caption_down.clone()));
    f.set("capOver", Val::Text(p.caption_over.clone()));
}

/// Read them back into `p`.
pub(crate) fn read31(f: &Form, p: &mut FieldProps) {
    let small = |id: &'static str| u8::try_from(f.pick(id)).unwrap_or(0);
    (p.options, p.exports) = choices31(f).into_iter().unzip();
    p.mark = small("mark");
    p.unison = f.pick("unison") == 1;
    p.layout = small("layout");
    p.highlight = small("light");
    p.caption_down = f.text("capDown");
    p.caption_over = f.text("capOver");
}

/// `new` where the dialog's values changed from `shown` (what it made of `base` when it
/// opened), else exactly `base`.
fn changed_only(new: FieldProps, shown: &FieldProps, base: &FieldProps) -> FieldProps {
    let mut p = new;
    macro_rules! keep {
        ($($field:ident),* $(,)?) => {
            $(if p.$field == shown.$field {
                p.$field.clone_from(&base.$field);
            })*
        };
    }
    keep!(
        name,
        tooltip,
        visibility,
        rotation,
        read_only,
        required,
        locked,
        line_style,
        thickness,
        border_color,
        fill_color,
        font_size,
        text_color,
        font,
        rtl,
        align,
        default_value,
        scroll,
        rich,
        max_len,
        password,
        file_select,
        spell_check,
        comb,
        multiline,
        options,
        exports,
        editable,
        multi_select,
        sort,
        commit_now,
        export_value,
        default_on,
        caption,
        caption_down,
        caption_over,
        layout,
        highlight,
        mark,
        unison,
        format,
        validate,
        calculate,
    );
    p
}

impl EditorWindow {
    /// The field properties the dialog's values describe; what it did not change is `target`'s
    /// own, also where the dialog shows it more coarsely.
    pub(crate) fn props_of11(&self, f: &Form, target: &FormField) -> FieldProps {
        let base = self
            .view()
            .map(|v| v.doc().field_props(target))
            .unwrap_or_default();
        let shown = self.props_shown11(&raw_form11(&base, target.kind), target);
        changed_only(self.props_shown11(f, target), &shown, &base)
    }

    /// The Options page of drop-downs, lists, check boxes, radio buttons and push buttons.
    pub(crate) fn options31(&self, f: &Form, kind: FieldKind) -> Vec<Ctl> {
        let t = |k: &str| self.t(k);
        let names = |keys: &[&str]| keys.iter().map(|k| t(k)).collect::<Vec<_>>();
        match kind {
            FieldKind::Combo | FieldKind::List => self.choice_page31(f, kind),
            FieldKind::CheckBox | FieldKind::Radio => {
                let radio = kind == FieldKind::Radio;
                let mut c = vec![
                    rlabel(190.0, 127.0, t("pdfEditor11.exportValue"), On::Always),
                    edit("export", [205.0, 112.0, 300.0, 30.0], On::Always),
                    rlabel(190.0, 174.0, t("pdfEditor11.markStyle"), On::Always),
                    combo(
                        "mark",
                        [205.0, 160.0, 180.0, 28.0],
                        names(&MARK_KEYS),
                        On::Always,
                    ),
                    check(
                        "defOn",
                        48.0,
                        225.0,
                        t(if radio {
                            "pdfEditor11.radioDefault"
                        } else {
                            "pdfEditor11.checkDefault"
                        }),
                    ),
                ];
                if radio {
                    c.push(check("unison", 48.0, 260.0, t("pdfEditor11.unison")));
                }
                c
            }
            _ => {
                let push = On::If("light", 3);
                let has = match &self.f11.picture {
                    Picture31::Kept => self.f11.target.as_ref().is_some_and(|x| {
                        self.view().is_some_and(|v| v.doc().has_button_picture(x))
                    }),
                    Picture31::Removed => false,
                    Picture31::Chosen(_) => true,
                };
                vec![
                    rlabel(190.0, 127.0, t("pdfEditor11.caption"), On::Always),
                    edit("caption", [205.0, 112.0, 380.0, 30.0], On::Always),
                    rlabel(190.0, 171.0, t("pdfEditor11.layout"), On::Always),
                    combo(
                        "layout",
                        [205.0, 157.0, 260.0, 28.0],
                        names(&LAYOUT_KEYS),
                        On::Always,
                    ),
                    button(
                        "picChoose",
                        [205.0, 196.0, 170.0, 30.0],
                        t("pdfEditor11.choosePicture"),
                        On::Always,
                    ),
                    button(
                        "picRemove",
                        [385.0, 196.0, 170.0, 30.0],
                        t("pdfEditor11.removePicture"),
                        if has { On::Always } else { On::Never },
                    ),
                    rlabel(190.0, 254.0, t("pdfEditor11.light"), On::Always),
                    combo(
                        "light",
                        [205.0, 240.0, 180.0, 28.0],
                        names(&LIGHT_KEYS),
                        On::Always,
                    ),
                    rlabel(190.0, 297.0, t("pdfEditor11.captionDown"), push),
                    edit("capDown", [205.0, 282.0, 380.0, 30.0], push),
                    rlabel(190.0, 337.0, t("pdfEditor11.captionOver"), push),
                    edit("capOver", [205.0, 322.0, 380.0, 30.0], push),
                ]
            }
        }
    }

    fn choice_page31(&self, f: &Form, kind: FieldKind) -> Vec<Ctl> {
        let t = |k: &str| self.t(k);
        let list = choices31(f);
        let default = f.text("dv");
        let items = list
            .iter()
            .map(|(o, e)| {
                let mut s = o.clone();
                if o != e {
                    s = format!("{s} ({e})");
                }
                if !default.is_empty() && (default == *e || default == *o) {
                    s = format!("{s} – {}", t("pdfEditor11.isDefault"));
                }
                s
            })
            .collect();
        let chosen = if f.pick("opts") > 0 {
            On::Always
        } else {
            On::Never
        };
        let side = |id, y, key: &str, on| button(id, [485.0, y, 110.0, 30.0], t(key), on);
        let mut v = vec![
            rlabel(150.0, 125.0, t("pdfEditor11.item"), On::Always),
            edit("item", [165.0, 110.0, 300.0, 30.0], On::Always),
            side("optAdd", 110.0, "pdfEditor11.add", On::Always),
            rlabel(150.0, 170.0, t("pdfEditor11.exportValue"), On::Always),
            edit("export", [165.0, 155.0, 300.0, 30.0], On::Always),
            label_on(48.0, 212.0, t("pdfEditor11.itemList"), On::Always),
            Ctl::ListBox {
                id: "opts",
                r: [48.0, 228.0, 417.0, 170.0],
                items,
                on: On::Always,
            },
            side("optUp", 228.0, "pdfEditor11.up", chosen),
            side("optDown", 266.0, "pdfEditor11.down", chosen),
            side("optDelete", 304.0, "pdfEditor11.deleteBtn", chosen),
            side("optDefault", 342.0, "pdfEditor11.makeDefault", chosen),
            check("sort", 48.0, 420.0, t("pdfEditor11.sortItems")),
        ];
        if kind == FieldKind::Combo {
            v.push(check("editable", 48.0, 450.0, t("pdfEditor11.allowCustom")));
            v.push(check("spell", 48.0, 480.0, t("pdfEditor11.spell")));
        } else {
            v.push(check("multiSel", 48.0, 450.0, t("pdfEditor11.multiSelect")));
        }
        v.push(check("commit", 48.0, 510.0, t("pdfEditor11.commitNow")));
        v
    }

    /// Buttons of the Options page; false when `id` is not one.
    pub(crate) fn options_button31(&mut self, id: &str) -> bool {
        if id == "picChoose" {
            self.push(ReaderRequest::PickFile {
                purpose: "fieldPicture31".into(),
                filters: crate::editor_window::image_filters(),
            });
            return true;
        }
        if id == "picRemove" {
            self.f11.picture = Picture31::Removed;
            if let Some((f, _)) = self.form8.last_mut() {
                f.set("layout", Val::Pick(0));
            }
            self.fprops11_after_input(usize::MAX - 1);
            return true;
        }
        if !matches!(
            id,
            "optAdd" | "optDelete" | "optUp" | "optDown" | "optDefault"
        ) {
            return false;
        }
        let Some((f, _)) = self.form8.last_mut() else {
            return true;
        };
        let mut list = choices31(f);
        let k = f.pick("opts");
        match id {
            "optAdd" => {
                let item = f.text("item").trim().to_owned();
                let export = f.text("export").trim().to_owned();
                if !item.is_empty() && !list.iter().any(|c| c.0 == item) {
                    let export = if export.is_empty() {
                        item.clone()
                    } else {
                        export
                    };
                    list.push((item, export));
                    f.set("item", Val::Text(String::new()));
                    f.set("export", Val::Text(String::new()));
                }
            }
            "optDelete" if k > 0 && k <= list.len() => {
                let gone = list.remove(k - 1);
                if f.text("dv") == gone.1 {
                    f.set("dv", Val::Text(String::new()));
                }
                f.set("opts", Val::Pick(0));
            }
            "optUp" if k > 1 && k <= list.len() => {
                list.swap(k - 1, k - 2);
                f.set("opts", Val::Pick(k - 1));
            }
            "optDown" if k > 0 && k < list.len() => {
                list.swap(k - 1, k);
                f.set("opts", Val::Pick(k + 1));
            }
            // Again on the default one: no default.
            "optDefault" if k > 0 && k <= list.len() => {
                let v = &list[k - 1].1;
                let v = if f.text("dv") == *v {
                    String::new()
                } else {
                    v.clone()
                };
                f.set("dv", Val::Text(v));
            }
            _ => {}
        }
        keep_choices(f, &list);
        self.fprops11_after_input(usize::MAX - 1);
        true
    }

    /// Field Selection of the Calculate page: every field on the left, the chosen ones in their
    /// order on the right.
    pub(crate) fn open_pick31(&mut self, f: &Form) {
        let me = self.f11.target.as_ref().map(|t| t.name.clone());
        let mut names: Vec<String> = Vec::new();
        for x in self.fields() {
            if Some(&x.name) != me.as_ref() && !names.contains(&x.name) {
                names.push(x.name);
            }
        }
        let have: Vec<String> = f
            .text("cfields")
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let d = Form::new(
            self.t("pdfEditor11.fieldSelection"),
            (640.0, 430.0),
            Vec::new(),
        )
        .with("picked", Val::Text(have.join("\n")));
        self.form8.push((d, FormWhat::Pick11(names)));
        self.show_pick31();
    }

    /// The controls of the Field Selection as its values are.
    fn show_pick31(&mut self) {
        let Some((mut d, FormWhat::Pick11(names))) = self.form8.pop() else {
            return;
        };
        let t = |k: &str| self.t(k);
        let list = |id, x, items| Ctl::ListBox {
            id,
            r: [x, 75.0, 240.0, 290.0],
            items,
            on: On::Always,
        };
        d.ctls = vec![
            label_on(17.0, 55.0, t("pdfEditor11.pickFields"), On::Always),
            list("all", 17.0, names.clone()),
            list("sel", 383.0, lines(&d, "picked")),
            button(
                "pickAdd",
                [269.0, 150.0, 102.0, 30.0],
                t("pdfEditor11.pickAdd"),
                On::IfNot("all", 0),
            ),
            button(
                "pickRemove",
                [269.0, 190.0, 102.0, 30.0],
                t("pdfEditor11.pickRemove"),
                On::IfNot("sel", 0),
            ),
            button(
                "ok",
                [432.0, 385.0, 91.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [532.0, 385.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        self.form8.push((d, FormWhat::Pick11(names)));
    }

    /// Buttons of the Field Selection over `names`; true when handled.
    pub(crate) fn pick_button31(&mut self, id: &str, names: &[String]) -> bool {
        let Some((d, _)) = self.form8.last_mut() else {
            return false;
        };
        let mut picked = lines(d, "picked");
        match id {
            "pickAdd" => {
                let name = d.pick("all").checked_sub(1).and_then(|i| names.get(i));
                if let Some(name) = name.filter(|n| !picked.contains(n)) {
                    picked.push(name.clone());
                }
                // On to the next one, for several in a row.
                let next = (d.pick("all") + 1).min(names.len());
                d.set("all", Val::Pick(next));
            }
            "pickRemove" => {
                let k = d.pick("sel");
                if k > 0 && k <= picked.len() {
                    picked.remove(k - 1);
                }
                d.set("sel", Val::Pick(k.min(picked.len())));
            }
            "ok" => {
                self.form8.pop();
                if let Some((p, _)) = self.form8.last_mut() {
                    p.set("cfields", Val::Text(picked.join(", ")));
                }
                return true;
            }
            _ => return false,
        }
        d.set("picked", Val::Text(picked.join("\n")));
        self.show_pick31();
        true
    }

    /// The picture picked for the push button of the open dialog.
    pub(crate) fn field_picture31(&mut self, purpose: &str, bytes: &[u8]) -> bool {
        if purpose != "fieldPicture31" {
            return false;
        }
        if self.f11.target.is_none() {
            return true;
        }
        if bo_pdfread::image_size(bytes).is_none() {
            let s = self.t("pdfEditor11.badPicture");
            self.set_status(&s);
            return true;
        }
        self.f11.picture = Picture31::Chosen(bytes.to_vec());
        if let Some((f, _)) = self.form8.last_mut() {
            if f.pick("layout") == 0 {
                f.set("layout", Val::Pick(1));
            }
        }
        self.fprops11_after_input(usize::MAX - 1);
        true
    }

    /// Write the dialog's values, the picture with them, as one undo step.
    pub(crate) fn write_props31(
        &mut self,
        target: &FormField,
        props: &FieldProps,
    ) -> Result<(), String> {
        let picture = std::mem::take(&mut self.f11.picture);
        self.doc_edit(|d| match &picture {
            Picture31::Kept => d.set_field_props(target, props),
            Picture31::Removed => d.set_field_props_picture(target, props, None),
            Picture31::Chosen(b) => d.set_field_props_picture(target, props, Some(NewImage(b))),
        })
    }
}

/// Words after an action's name in the list.
pub(crate) fn action_detail31(k: &FieldActionKind) -> String {
    match k {
        FieldActionKind::WebLink(s)
        | FieldActionKind::Submit(s)
        | FieldActionKind::OpenFile(s)
        | FieldActionKind::ImportData(s)
        | FieldActionKind::MenuItem(s)
        | FieldActionKind::ShowHide(s, _)
        | FieldActionKind::Other { name: s, .. } => format!(": {s}"),
        FieldActionKind::GoTo(p) => format!(": {}", p + 1),
        FieldActionKind::ResetForm | FieldActionKind::JavaScript(_) => String::new(),
    }
}

#[cfg(test)]
#[path = "editor_fields31_tests.rs"]
mod tests;
