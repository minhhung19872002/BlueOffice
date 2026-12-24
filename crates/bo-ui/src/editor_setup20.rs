//! Round 20 of BlueEditor: Reading Option and Setup Assistant of the Accessibility tab. Both
//! set what this program does with a document: the order and range Read Aloud speaks in, the
//! page layout, zoom and colours documents open with, and the highlight of form fields.
//! Settings the program has no effect for are not offered.
use crate::editor_check18::Dlg18;
use crate::editor_form8::{button, check, combo, label, radio, spin, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::reader_window::prefs6::Access20;

/// The assistant while it is open.
#[derive(Debug, Default, Clone)]
pub(crate) struct Setup20 {
    /// 0 screen readers, 1 screen magnifiers, 2 all options.
    kind: usize,
    /// Place in [`Setup20::screens`].
    at: usize,
    access: Access20,
    fields: bool,
}

/// Screens of the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Start,
    Colours,
    Order,
    Pages,
}

impl Setup20 {
    fn screens(&self) -> &'static [Screen] {
        use Screen::{Colours, Order, Pages, Start};
        match self.kind {
            0 => &[Start, Order, Pages],
            1 => &[Start, Colours, Pages],
            _ => &[Start, Colours, Order, Pages],
        }
    }

    fn screen(&self) -> Screen {
        self.screens()
            .get(self.at)
            .copied()
            .unwrap_or(Screen::Start)
    }

    /// Take over what the shown screen holds.
    fn keep(&mut self, f: &Form) {
        let on = |id: &str| f.pick(id) == 1;
        match self.screen() {
            Screen::Start => self.kind = f.pick("kind20"),
            Screen::Colours => {
                self.access.dark = on("dark20");
                self.access.pair = f.pick("pair20");
                self.access.tint = f.pick("tint20");
                self.access.required = f.pick("req20");
                self.fields = on("fields20");
                self.access.smooth_text = !on("rough24");
                self.access.caret = on("caret24");
            }
            Screen::Order => {
                take_order(&mut self.access, f);
                self.access.ask_untagged = on("ask24");
            }
            Screen::Pages => {
                take_range(&mut self.access, f);
                self.access.layout = f.pick("layout20");
                self.access.zoom = f.pick("zoom20");
                self.access.reopen = on("reopen20");
            }
        }
    }
}

fn take_order(a: &mut Access20, f: &Form) {
    a.order = f.pick("order20");
    a.over_tags = f.pick("over20") == 1;
}

fn take_range(a: &mut Access20, f: &Form) {
    a.whole = f.pick("range20") == 1;
    a.large_visible = f.pick("large20") == 1;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = f.num("pages20", 50.0).clamp(1.0, 9999.0) as usize;
    a.large = n;
}

impl EditorWindow {
    fn t20(&self, k: &str) -> String {
        self.t(&format!("pdfEditor20.{k}"))
    }

    /// Reading order: list, and whether it also holds for tagged documents.
    fn order_controls20(&self, y: f32) -> Vec<Ctl> {
        vec![
            label(40.0, y, self.t20("orderLabel")),
            combo(
                "order20",
                [200.0, y - 14.0, 440.0, 28.0],
                ["orderLayout", "orderRows", "orderRaw"]
                    .iter()
                    .map(|k| self.t20(k))
                    .collect(),
                On::Always,
            ),
            check("over20", 40.0, y + 40.0, self.t20("overTags")),
            label(64.0, y + 66.0, self.t20("overNote")),
        ]
    }

    /// Pages shown or the whole document, and the rule for large ones.
    fn range_controls20(&self, y: f32) -> Vec<Ctl> {
        vec![
            radio("range20", 0, 40.0, y, self.t20("rangeShown")),
            radio("range20", 1, 40.0, y + 32.0, self.t20("rangeAll")),
            check("large20", 64.0, y + 64.0, self.t20("rangeLarge")),
            label(88.0, y + 98.0, self.t20("rangeMin")),
            spin(
                "pages20",
                [330.0, y + 83.0, 100.0, 30.0],
                1.0,
                (1.0, 9999.0),
                On::If("large20", 1),
            ),
        ]
    }

    fn with_access20(f: Form, a: &Access20) -> Form {
        f.with("order20", Val::Pick(a.order))
            .with("over20", Val::Pick(usize::from(a.over_tags)))
            .with("range20", Val::Pick(usize::from(a.whole)))
            .with("large20", Val::Pick(usize::from(a.large_visible)))
            .with("pages20", Val::Text(a.large.to_string()))
            .with("layout20", Val::Pick(a.layout))
            .with("zoom20", Val::Pick(a.zoom))
            .with("pair20", Val::Pick(a.pair))
            .with("tint20", Val::Pick(a.tint))
            .with("req20", Val::Pick(a.required))
            .with("reopen20", Val::Pick(usize::from(a.reopen)))
            .with("rough24", Val::Pick(usize::from(!a.smooth_text)))
            .with("caret24", Val::Pick(usize::from(a.caret)))
            .with("ask24", Val::Pick(usize::from(a.ask_untagged)))
    }

    /// Reading Option: how this document is read aloud, then Start.
    pub(crate) fn open_read_option20(&mut self) {
        let mut c = vec![Ctl::Group {
            r: [20.0, 50.0, 675.0, 140.0],
            label: self.t20("orderGroup"),
        }];
        c.extend(self.order_controls20(90.0));
        c.push(Ctl::Group {
            r: [20.0, 210.0, 675.0, 160.0],
            label: self.t20("rangeGroup"),
        });
        c.extend(self.range_controls20(245.0));
        c.push(label(20.0, 395.0, self.t20("readNote")));
        c.push(button(
            "ok",
            [440.0, 430.0, 122.0, 33.0],
            self.t20("start"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [573.0, 430.0, 122.0, 33.0],
            self.t("pdfReader.cancel"),
            On::Always,
        ));
        let f = Form::new(self.t("pdfEditor18.option"), (715.0, 490.0), c);
        let f = Self::with_access20(f, self.r.access20());
        self.c18_open(f, Dlg18::ReadOption);
    }

    pub(crate) fn read_option20_ok(&mut self, f: &Form) {
        let mut a = self.r.access20().clone();
        take_order(&mut a, f);
        take_range(&mut a, f);
        let highlight = !self.x.plain_fields;
        let save = self.r.set_access20(a, highlight);
        self.push(save);
        self.run("read.option20", &crate::editor_window::Estimate);
    }

    /// Stored choices were read: fields are highlighted or not from the start.
    pub(crate) fn load_access20(&mut self) {
        self.x.plain_fields = !self.r.fields_highlighted20();
    }

    pub(crate) fn open_setup20(&mut self) {
        self.setup20 = Setup20 {
            kind: 2,
            at: 0,
            access: self.r.access20().clone(),
            fields: !self.x.plain_fields,
        };
        self.show_setup20();
    }

    fn show_setup20(&mut self) {
        let s = self.setup20.clone();
        let n = s.screens().len();
        let head = self
            .t20("screen")
            .replace("{{n}}", &(s.at + 1).to_string())
            .replace("{{count}}", &n.to_string());
        let mut c = Vec::new();
        match s.screen() {
            Screen::Start => {
                c.push(label(30.0, 66.0, self.t20("setupIntro")));
                c.push(label(30.0, 90.0, self.t20("setupIntro2")));
                for (k, key) in ["forReaders", "forMagnifiers", "forAll"].iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let y = 140.0 + 36.0 * k as f32;
                    c.push(radio("kind20", k, 40.0, y, self.t20(key)));
                }
                c.push(button(
                    "skip20",
                    [40.0, 280.0, 420.0, 33.0],
                    self.t20("recommended"),
                    On::Always,
                ));
                c.push(label(40.0, 335.0, self.t20("recommendedNote")));
            }
            Screen::Colours => {
                c.push(label(30.0, 66.0, self.t20("coloursIntro")));
                c.push(check("dark20", 40.0, 116.0, self.t20("dark")));
                c.push(label(64.0, 142.0, self.t20("darkNote")));
                let list = |keys: &[&str]| keys.iter().map(|k| self.t20(k)).collect();
                c.push(label(64.0, 184.0, self.t20("pair")));
                c.push(combo(
                    "pair20",
                    [330.0, 170.0, 300.0, 28.0],
                    list(&["pairWhite", "pairYellow", "pairGreen", "pairBlack"]),
                    On::If("dark20", 1),
                ));
                c.push(check("fields20", 40.0, 236.0, self.t20("fields")));
                for (id, key, y) in [("tint20", "tint", 278.0), ("req20", "required", 320.0)] {
                    c.push(label(64.0, y, self.t20(key)));
                    c.push(combo(
                        id,
                        [330.0, y - 14.0, 300.0, 28.0],
                        list(&[
                            "tintBlue",
                            "tintWhite",
                            "tintYellow",
                            "tintGreen",
                            "tintPink",
                            "tintGrey",
                        ]),
                        On::If("fields20", 1),
                    ));
                }
                c.push(check("rough24", 40.0, 372.0, self.t20("rough")));
                c.push(check("caret24", 40.0, 414.0, self.t20("caret")));
                c.push(label(64.0, 440.0, self.t20("caretNote")));
            }
            Screen::Order => {
                c.push(label(30.0, 66.0, self.t20("orderIntro")));
                c.extend(self.order_controls20(120.0));
                c.push(check("ask24", 40.0, 236.0, self.t20("askUntagged")));
            }
            Screen::Pages => {
                let (zooms, layouts) = self.r.view_choices20();
                c.push(label(30.0, 66.0, self.t20("rangeGroup")));
                c.extend(self.range_controls20(104.0));
                c.push(label(30.0, 256.0, self.t20("opensWith")));
                for (id, key, y, items) in [
                    ("layout20", "layout", 296.0, layouts),
                    ("zoom20", "zoom", 338.0, zooms),
                ] {
                    c.push(label(40.0, y, self.t20(key)));
                    c.push(combo(id, [200.0, y - 14.0, 300.0, 28.0], items, On::Always));
                }
            }
        }
        if s.screen() == Screen::Pages {
            c.push(check("reopen20", 40.0, 390.0, self.t20("reopen")));
        }
        let last = s.at + 1 == n;
        c.push(button(
            "prev18",
            [340.0, 630.0, 122.0, 33.0],
            self.t("pdfEditor18.previous"),
            if s.at > 0 { On::Always } else { On::Never },
        ));
        c.push(button(
            if last { "ok" } else { "next18" },
            [475.0, 630.0, 122.0, 33.0],
            if last {
                self.t20("done")
            } else {
                self.t("pdfEditor18.next")
            },
            On::Always,
        ));
        c.push(button(
            "cancel",
            [610.0, 630.0, 122.0, 33.0],
            self.t("pdfReader.cancel"),
            On::Always,
        ));
        let mut f = Form::new(head, (752.0, 685.0), c)
            .with("kind20", Val::Pick(s.kind))
            .with("dark20", Val::Pick(usize::from(s.access.dark)))
            .with("fields20", Val::Pick(usize::from(s.fields)));
        f.default = if last { "ok" } else { "next18" };
        self.c18_open(Self::with_access20(f, &s.access), Dlg18::Setup);
    }

    pub(crate) fn setup20_turn(&mut self, on: bool) {
        let Some((f, _)) = self.form8.pop() else {
            return;
        };
        self.setup20.keep(&f);
        self.setup20.at = if on {
            self.setup20.at + 1
        } else {
            self.setup20.at.saturating_sub(1)
        };
        self.show_setup20();
    }

    /// "Use the recommended settings": those a new installation has.
    pub(crate) fn setup20_skip(&mut self) {
        self.form8.pop();
        self.setup20.access = Access20::default();
        self.setup20.fields = true;
        self.finish_setup20();
    }

    pub(crate) fn setup20_ok(&mut self, f: &Form) {
        self.setup20.keep(f);
        self.finish_setup20();
    }

    fn finish_setup20(&mut self) {
        let s = std::mem::take(&mut self.setup20);
        let save = self.r.set_access20(s.access, s.fields);
        self.push(save);
        self.x.plain_fields = !s.fields;
        self.r.show_as20();
        let text = self.t20("setupDone");
        self.set_status(&text);
        self.refresh20();
    }
}
