//! The Customize Tools dialog of the PDF windows (rounds 27 and 28, a child of
//! `reader_window`): Quick Access Toolbar, Keyboard and Ribbon. Places and sizes follow the
//! reference (black-box, 125 %).
use super::custom28::{key_name, Cmd28, Custom28, Group28, Tab28, MOST_GROUPS, MOST_ITEMS, OWN};
use super::ids25::Dlg;
use super::quick27::{Quick, MOST, SEPARATOR};
use super::{ReaderRequest, ReaderWindow};
use crate::editor_form8::{button, check, combo, edit, group, label, text_w};
use crate::editor_form8::{Ctl, Form, Look28, On, Row28, Val};
use crate::Input;

/// Pages of the dialog.
const QUICK: usize = 0;
const KEYBOARD: usize = 1;
const RIBBON: usize = 2;

/// The reader's Typewriter; the editor has its own.
const TYPEWRITER: &str = "tool.textbox";

/// Commands offered first on the Ribbon page.
const POPULAR: [&str; 13] = [
    "search.advanced",
    "file.close",
    "tool.highlight",
    "file.open",
    "file.print",
    "rotate.left",
    "rotate.right",
    "file.saveAs",
    TYPEWRITER,
    "edit.undo",
    "edit.redo",
    "zoom.in",
    "zoom.out",
];

/// A line of the ribbon's tree: the tab, a group of it, a command of that (by place).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    tab: usize,
    group: Option<usize>,
    item: Option<usize>,
}

/// State of the dialog.
#[derive(Debug, Default)]
pub(crate) struct Dialog28 {
    page: usize,
    /// The Quick Access buttons and the rest as they will be after OK.
    pub(super) quick: Vec<Quick>,
    pub(super) work: Custom28,
    /// Category of the page's left list, and the commands it shows.
    category: usize,
    pub(super) offered: Vec<Cmd28>,
    /// The ribbon's tree: open tabs (by number) and groups, its lines.
    open: Vec<(usize, Option<usize>)>,
    lines: Vec<Line>,
}

fn row(c: &Cmd28) -> Row28 {
    Row28 {
        icon: c.icon,
        arrow: c.menu,
        ..Row28::default()
    }
}

impl ReaderWindow {
    pub(super) fn open_quick27(&mut self) {
        let mut work = self.custom28.clone();
        work.tabs = self.all_tabs28(&work);
        self.dialog28 = Dialog28 {
            quick: self.quick_list27(),
            work,
            ..Dialog28::default()
        };
        let f = self.page28(QUICK);
        self.push25(f, Dlg::Quick27);
        self.fill28(true);
    }

    fn categories28(&self) -> Vec<String> {
        let mut v = vec![self.t("pdfReader.tabs.file")];
        v.extend(self.tab_label_keys().iter().skip(1).map(|k| self.t(k)));
        v.push(self.t("pdfRound28.other"));
        v
    }

    /// Commands of category `k`: File, the app's tabs, the others.
    fn category28(&self, k: usize) -> Vec<Cmd28> {
        match k {
            0 => self.file_commands28(),
            k if k <= self.app_tabs28() => self.tab_commands28(k - 1),
            _ => self.other_commands28(),
        }
    }

    fn page28(&self, page: usize) -> Form {
        let t = |k: &str| self.t(k);
        let mut c = vec![Ctl::Box {
            r: [21.0, 78.0, 962.0, 597.0],
        }];
        let mut x = 23.0;
        let tabs = [
            "pdfRound27.customize",
            "pdfRound28.keyboard",
            "pdfRound28.customizeRibbon",
        ];
        for (k, key) in tabs.iter().enumerate() {
            let name = t(key);
            let w = (text_w(&name, 16.0) + 14.0).round();
            c.push(Ctl::Tab {
                k,
                x,
                w,
                label: name,
            });
            x += w + 5.0;
        }
        let list = |id, r| Ctl::ListBox {
            id,
            r,
            items: Vec::new(),
            on: On::Always,
        };
        match page {
            QUICK => c.extend([
                label(35.0, 108.0, t("pdfRound28.chooseCommands")),
                combo(
                    "category",
                    [35.0, 129.0, 345.0, 29.0],
                    self.categories28(),
                    On::Always,
                ),
                label(35.0, 183.0, t("pdfRound28.commands")),
                list("offered", [35.0, 204.0, 345.0, 405.0]),
                button(
                    "add",
                    [390.0, 342.0, 110.0, 35.0],
                    t("pdfRound28.add"),
                    On::IfNot("offered", 0),
                ),
                button(
                    "remove",
                    [390.0, 412.0, 110.0, 35.0],
                    t("pdfRound28.remove"),
                    On::IfNot("bar", 0),
                ),
                label(510.0, 183.0, t("pdfRound27.toolbar")),
                list("bar", [510.0, 204.0, 345.0, 405.0]),
                button(
                    "up",
                    [865.0, 342.0, 110.0, 35.0],
                    t("pdfRound28.up"),
                    On::If("canUp", 1),
                ),
                button(
                    "down",
                    [865.0, 412.0, 110.0, 35.0],
                    t("pdfRound28.down"),
                    On::If("canDown", 1),
                ),
                check("below", 35.0, 629.0, t("pdfRound27.belowCheck")),
                button(
                    "reset",
                    [510.0, 619.0, 125.0, 35.0],
                    t("pdfRound27.reset"),
                    On::Always,
                ),
            ]),
            KEYBOARD => c.extend([
                label(35.0, 108.0, t("pdfRound28.categories")),
                list("categories", [35.0, 127.0, 185.0, 530.0]),
                label(235.0, 108.0, t("pdfRound28.command")),
                list("offered", [235.0, 127.0, 740.0, 280.0]),
                button(
                    "unassign",
                    [695.0, 417.0, 125.0, 35.0],
                    t("pdfRound28.remove"),
                    On::If("hasKeys", 1),
                ),
                button(
                    "resetKeys",
                    [850.0, 417.0, 125.0, 35.0],
                    t("pdfRound28.resetAll"),
                    On::Always,
                ),
                group(t("pdfRound28.pressNew"), [235.0, 467.0, 740.0, 190.0]),
                label(258.0, 508.0, String::new()),
                edit("keys", [250.0, 532.0, 437.0, 35.0], On::IfNot("offered", 0)),
                button(
                    "assign",
                    [708.0, 532.0, 125.0, 35.0],
                    t("pdfRound28.assign"),
                    On::If("canAssign", 1),
                ),
                label(258.0, 594.0, String::new()),
            ]),
            _ => {
                let mut from = vec![
                    t("pdfRound27.popular"),
                    t("pdfRound28.notInRibbon"),
                    t("pdfRound27.allCommands"),
                ];
                from.extend(self.categories28());
                from.pop();
                c.extend([
                    label(48.0, 108.0, t("pdfRound27.chooseFrom")),
                    combo("category", [48.0, 127.0, 360.0, 29.0], from, On::Always),
                    list("offered", [48.0, 172.0, 357.0, 440.0]),
                    button(
                        "addItem",
                        [415.0, 364.0, 100.0, 35.0],
                        t("pdfRound28.add"),
                        On::If("canAdd", 1),
                    ),
                    button(
                        "removeItem",
                        [415.0, 419.0, 100.0, 35.0],
                        t("pdfRound28.remove"),
                        On::If("canRemove", 1),
                    ),
                    label(523.0, 108.0, t("pdfRound28.customizeTheRibbon")),
                    combo(
                        "tabsOf",
                        [523.0, 127.0, 357.0, 29.0],
                        [
                            "pdfRound29.allTabs",
                            "pdfRound29.mainTabs",
                            "pdfRound29.laterTabs",
                        ]
                        .map(t)
                        .to_vec(),
                        On::Always,
                    ),
                    list("tree", [523.0, 172.0, 357.0, 365.0]),
                    button(
                        "itemUp",
                        [893.0, 364.0, 45.0, 35.0],
                        "▲".into(),
                        On::If("canUp", 1),
                    ),
                    button(
                        "itemDown",
                        [893.0, 419.0, 45.0, 35.0],
                        "▼".into(),
                        On::If("canDown", 1),
                    ),
                    button(
                        "newTab",
                        [523.0, 542.0, 112.0, 35.0],
                        t("pdfRound28.newTab"),
                        On::Always,
                    ),
                    button(
                        "newGroup",
                        [645.0, 542.0, 112.0, 35.0],
                        t("pdfRound28.newGroup"),
                        On::IfNot("tree", 0),
                    ),
                    button(
                        "rename",
                        [768.0, 542.0, 112.0, 35.0],
                        t("pdfRound28.rename"),
                        On::If("canName", 1),
                    ),
                    label(523.0, 600.0, t("pdfRound28.customizations")),
                    button(
                        "import",
                        [523.0, 622.0, 115.0, 35.0],
                        t("pdfRound28.import"),
                        On::Always,
                    ),
                    button(
                        "export",
                        [645.0, 622.0, 115.0, 35.0],
                        t("pdfRound28.export"),
                        On::Always,
                    ),
                    button(
                        "resetRibbon",
                        [768.0, 622.0, 115.0, 35.0],
                        t("pdfRound27.reset"),
                        On::Always,
                    ),
                ]);
            }
        }
        c.extend([
            button(
                "ok",
                [721.0, 697.0, 125.0, 35.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [859.0, 697.0, 125.0, 35.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ]);
        let mut f = Form::new(t("pdfRound28.customizeTools"), (1005.0, 758.0), c)
            .with("tab", Val::Pick(page))
            .with("category", Val::Pick(0))
            .with("categories", Val::Pick(1))
            .with("offered", Val::Pick(1))
            .with("bar", Val::Pick(1))
            .with("tree", Val::Pick(2))
            .with("tabsOf", Val::Pick(0))
            .with("below", Val::Pick(usize::from(self.quick_below27())));
        f.icons = self.icon_fn26();
        f.white = true;
        f.tick = Some(self.theme.accent);
        f.tab_y = 50.0;
        f
    }

    /// The name of a Quick Access command.
    fn quick_name28(&self, all: &[Cmd28], q: Quick) -> Cmd28 {
        if q == SEPARATOR {
            return self.separator28();
        }
        let c = all.iter().find(|c| c.id == q.0).cloned();
        c.unwrap_or_else(|| Cmd28 {
            id: q.0,
            icon: q.1,
            name: q.0.to_owned(),
            menu: false,
        })
    }

    fn separator28(&self) -> Cmd28 {
        Cmd28 {
            id: SEPARATOR.0,
            icon: "",
            name: self.t("pdfRound28.separator"),
            menu: false,
        }
    }

    /// Bring the page's lists up to date (`offered`: the left one too).
    pub(super) fn fill28(&mut self, offered: bool) {
        if offered {
            let k = self.dialog28.category;
            self.dialog28.offered = match self.dialog28.page {
                QUICK => {
                    let mut v = vec![self.separator28()];
                    v.extend(self.category28(k));
                    v
                }
                KEYBOARD => self.category28(k),
                _ => self.offered_ribbon28(k),
            };
        }
        let all = self.all_commands28();
        let list = std::mem::take(&mut self.dialog28.offered);
        let rows: Vec<Row28> = list
            .iter()
            .map(|c| Row28 {
                right: if self.dialog28.page == KEYBOARD {
                    self.dialog28.work.keys_of(c.id).join(", ")
                } else {
                    String::new()
                },
                ..row(c)
            })
            .collect();
        let names: Vec<String> = list.iter().map(|c| c.name.clone()).collect();
        self.dialog28.offered = list;
        let height = [31.0, 27.0, 26.0][self.dialog28.page.min(2)];
        let bar: Vec<Cmd28> = (self.dialog28.quick.iter())
            .map(|q| self.quick_name28(&all, *q))
            .collect();
        let categories = self.categories28();
        let tree = self.tree28(&all);
        let page = self.dialog28.page;
        let Some((f, Dlg::Quick27)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let mut put = |id: &'static str, names: &[String], height: f32, rows: Vec<Row28>| {
            f.set_items(id, names);
            f.looks.insert(id, Look28 { height, rows });
        };
        put("offered", &names, height, rows);
        match page {
            QUICK => {
                let names: Vec<String> = bar.iter().map(|c| c.name.clone()).collect();
                put("bar", &names, 31.0, bar.iter().map(row).collect());
                let (at, n) = (f.pick("bar"), bar.len());
                f.set("canUp", Val::Pick(usize::from(at > 1)));
                f.set("canDown", Val::Pick(usize::from(at >= 1 && at < n)));
            }
            KEYBOARD => put("categories", &categories, 27.0, Vec::new()),
            _ => {
                let names: Vec<String> = tree.iter().map(|t| t.0.clone()).collect();
                put(
                    "tree",
                    &names,
                    26.0,
                    tree.into_iter().map(|t| t.1).collect(),
                );
            }
        }
        match page {
            KEYBOARD => self.fill_keys28(&all),
            RIBBON => self.fill_ribbon28(),
            _ => {}
        }
    }

    // ---- Keyboard page -------------------------------------------------------------------------

    fn chosen_command28(&self) -> Option<Cmd28> {
        let (f, _) = self.ids25.dlg.last()?;
        let at = f.pick("offered").checked_sub(1)?;
        self.dialog28.offered.get(at).cloned()
    }

    fn fill_keys28(&mut self, all: &[Cmd28]) {
        let categories = self.categories28();
        let chosen = self.chosen_command28();
        let line = chosen.as_ref().map_or_else(String::new, |c| {
            let k = self.dialog28.category;
            let tab = categories.get(k).cloned().unwrap_or_default();
            format!("{tab} › {}:", c.name)
        });
        let Some((f, _)) = self.ids25.dlg.last() else {
            return;
        };
        let key = f.text("keys");
        let work = &self.dialog28.work;
        let has = chosen.as_ref().map_or(0, |c| work.keys_of(c.id).len());
        let taken = work.command_of(&key);
        let mine = chosen.as_ref().is_some_and(|c| taken == Some(c.id));
        let note = match taken {
            _ if key.is_empty() => String::new(),
            None => self.t("pdfRound28.notAssigned"),
            Some(id) => {
                let name = all.iter().find(|c| c.id == id);
                let name = name.map_or(id, |c| c.name.as_str());
                self.t("pdfRound28.assignedTo").replace("{{name}}", name)
            }
        };
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        for (y, text) in [(508.0, line), (594.0, note)] {
            for c in &mut f.ctls {
                if let Ctl::Label { y: at, text: s, .. } = c {
                    if (*at - y).abs() < 0.5 {
                        s.clone_from(&text);
                    }
                }
            }
        }
        f.set("hasKeys", Val::Pick(usize::from(has > 0)));
        let can = !key.is_empty() && !mine && chosen.is_some();
        f.set("canAssign", Val::Pick(usize::from(can)));
    }

    /// Keys pressed in the shortcut box are written there; `true` when it took the input.
    pub(super) fn capture28(&mut self, input: &Input) -> bool {
        let Some((f, Dlg::Quick27)) = self.ids25.dlg.last_mut() else {
            return false;
        };
        let at = f.focus.and_then(|i| f.ctls.get(i));
        if !matches!(at, Some(Ctl::Edit { id: "keys", .. })) {
            return false;
        }
        let text = match input {
            Input::Text(_) => return true,
            Input::Key(crate::Key::Escape | crate::Key::Enter | crate::Key::Tab, _) => {
                return false
            }
            Input::Key(crate::Key::Backspace | crate::Key::Delete, _) => String::new(),
            Input::Key(..) => match key_name(input) {
                Some(k) => k,
                None => return true,
            },
            _ => return false,
        };
        f.set("keys", Val::Text(text));
        self.fill28(false);
        true
    }

    // ---- Ribbon page ---------------------------------------------------------------------------

    fn offered_ribbon28(&self, k: usize) -> Vec<Cmd28> {
        let all = self.all_commands28();
        match k {
            0 => {
                let find = |id: &&str| {
                    let id = match (*id, self.profile.is_some()) {
                        (TYPEWRITER, true) => "cm.typewriter",
                        _ => *id,
                    };
                    all.iter().find(|c| c.id == id).cloned()
                };
                // The reader's list has neither Print nor Redo (reference, round 31).
                let editor = self.profile.is_some();
                POPULAR
                    .iter()
                    .filter(|id| editor || !matches!(**id, "file.print" | "edit.redo"))
                    .filter_map(find)
                    .collect()
            }
            1 => {
                let on = |c: &Cmd28| {
                    (0..self.app_tabs28()).any(|t| self.built_items(t).iter().any(|i| i.0 == c.id))
                };
                all.into_iter().filter(|c| !on(c)).collect()
            }
            2 => {
                let mut all = all;
                all.sort_by_key(|c| c.name.to_lowercase());
                all
            }
            k => self.category28(k - 3),
        }
    }

    /// The groups of a tab, the app's written out.
    fn groups28(&self, t: &Tab28) -> Vec<Group28> {
        t.groups
            .clone()
            .unwrap_or_else(|| self.built_groups28(t.id))
    }

    fn built_groups28(&self, tab: usize) -> Vec<Group28> {
        let n = super::fold21::group_items21(self.built_items(tab)).len();
        (0..n)
            .map(|i| Group28 {
                from: Some(i),
                ..Group28::default()
            })
            .collect()
    }

    /// Name and commands of a group.
    fn group28(&self, tab: usize, g: &Group28, all: &[Cmd28]) -> (String, Vec<Cmd28>) {
        let find = |id: &str| all.iter().find(|c| c.id == id).cloned();
        let Some(i) = g.from else {
            let cmds = g.items.iter().filter_map(|id| find(id)).collect();
            return (g.name.clone(), cmds);
        };
        let items = super::fold21::group_items21(self.built_items(tab));
        let Some(items) = items.get(i) else {
            return (g.name.clone(), Vec::new());
        };
        let cmds: Vec<Cmd28> = items.iter().filter_map(|i| find(i.0)).collect();
        let name = if !g.name.is_empty() {
            g.name.clone()
        } else if let Some(k) = super::fold21::group_name21(items) {
            self.t(k)
        } else {
            cmds.first().map_or_else(String::new, |c| c.name.clone())
        };
        (name, cmds)
    }

    /// The lines of the ribbon's tree.
    fn tree28(&mut self, all: &[Cmd28]) -> Vec<(String, Row28)> {
        if self.dialog28.page != RIBBON {
            return Vec::new();
        }
        let (mut out, mut lines) = (Vec::new(), Vec::new());
        let d = &self.dialog28;
        // Round 29: the ribbon's own tabs, then those that come with what is open.
        let which = self.ids25.dlg.last().map_or(0, |d| d.0.pick("tabsOf"));
        let mut of: Vec<(usize, &Tab28)> = d.work.tabs.iter().enumerate().collect();
        of.sort_by_key(|(_, t)| self.contextual29(t.id));
        let mut kind = None;
        for (tab, t) in of {
            let later = self.contextual29(t.id);
            if which == 1 && later || which == 2 && !later {
                continue;
            }
            if kind != Some(later) {
                kind = Some(later);
                lines.push(Line {
                    tab: usize::MAX,
                    group: None,
                    item: None,
                });
                let key = if later {
                    "pdfRound29.laterTabs"
                } else {
                    "pdfRound29.mainTabs"
                };
                out.push((
                    self.t(key),
                    Row28 {
                        shape: crate::editor_form8::Shape29::Head,
                        ..Row28::default()
                    },
                ));
            }
            let open = d.open.contains(&(t.id, None));
            lines.push(Line {
                tab,
                group: None,
                item: None,
            });
            out.push((
                self.tab_name28(t),
                Row28 {
                    fold: Some(open),
                    check: Some(t.shown),
                    ..Row28::default()
                },
            ));
            if !open {
                continue;
            }
            for (k, g) in self.groups28(t).iter().enumerate() {
                let open = d.open.contains(&(t.id, Some(k)));
                let (name, cmds) = self.group28(t.id, g, all);
                lines.push(Line {
                    tab,
                    group: Some(k),
                    item: None,
                });
                out.push((
                    name,
                    Row28 {
                        indent: 26.0,
                        fold: (!cmds.is_empty()).then_some(open),
                        ..Row28::default()
                    },
                ));
                for (i, c) in cmds.iter().enumerate().filter(|_| open) {
                    lines.push(Line {
                        tab,
                        group: Some(k),
                        item: Some(i),
                    });
                    out.push((
                        c.name.clone(),
                        Row28 {
                            indent: 52.0,
                            ..row(c)
                        },
                    ));
                }
            }
        }
        self.dialog28.lines = lines;
        out
    }

    fn line28(&self) -> Option<Line> {
        let (f, _) = self.ids25.dlg.last()?;
        let at = f.pick("tree").checked_sub(1)?;
        let l = self.dialog28.lines.get(at).copied();
        l.filter(|l| l.tab != usize::MAX)
    }

    /// Whether the line's group is one of the user's own.
    fn own_group28(&self, l: Line) -> bool {
        let t = self.dialog28.work.tabs.get(l.tab);
        let g = t.and_then(|t| t.groups.as_ref()).zip(l.group);
        g.and_then(|(g, k)| g.get(k))
            .is_some_and(|g| g.from.is_none())
    }

    fn fill_ribbon28(&mut self) {
        let Some(l) = self.line28() else {
            // A heading.
            if let Some((f, _)) = self.ids25.dlg.last_mut() {
                for id in ["canAdd", "canRemove", "canUp", "canDown", "canName"] {
                    f.set(id, Val::Pick(0));
                }
            }
            return;
        };
        let Some(t) = self.dialog28.work.tabs.get(l.tab) else {
            return;
        };
        let own = self.own_group28(l);
        let groups = self.groups28(t);
        // Its place among its likes.
        let (at, n) = match (l.group, l.item) {
            (Some(g), Some(i)) if own => (i, groups.get(g).map_or(0, |g| g.items.len())),
            (Some(_), Some(_)) => (0, 1),
            (Some(g), None) => (g, groups.len()),
            _ => (l.tab, self.dialog28.work.tabs.len()),
        };
        let remove = match (l.group, l.item) {
            (Some(_), Some(_)) => own,
            (Some(_), None) => true,
            _ => t.id >= OWN,
        };
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let add = own && f.pick("offered") > 0;
        for (id, on) in [
            ("canAdd", add),
            ("canRemove", remove),
            ("canUp", at > 0),
            ("canDown", at + 1 < n),
            ("canName", l.item.is_none()),
        ] {
            f.set(id, Val::Pick(usize::from(on)));
        }
    }

    /// The groups of tab `tab` (by place) to change.
    fn groups_mut28(&mut self, tab: usize) -> Option<&mut Vec<Group28>> {
        let t = self.dialog28.work.tabs.get(tab)?;
        let groups = self.groups28(t);
        let t = self.dialog28.work.tabs.get_mut(tab)?;
        Some(t.groups.get_or_insert(groups))
    }

    /// Choose line `l` of the tree and show it.
    fn choose28(&mut self, l: Line) {
        self.fill28(false);
        let at = self.dialog28.lines.iter().position(|x| *x == l);
        if let (Some(i), Some((f, _))) = (at, self.ids25.dlg.last_mut()) {
            f.set("tree", Val::Pick(i + 1));
            f.show_row("tree");
        }
        self.fill28(false);
    }

    fn unfold28(&mut self, tab: usize, group: Option<usize>) {
        if !self.dialog28.open.contains(&(tab, group)) {
            self.dialog28.open.push((tab, group));
        }
    }

    fn ribbon_button28(&mut self, id: &str) {
        let Some(l) = self.line28() else { return };
        let mut to = l;
        match (id, l.group, l.item) {
            ("addItem", Some(g), _) if self.own_group28(l) => {
                let Some(c) = self.chosen_command28() else {
                    return;
                };
                let Some(list) = self.groups_mut28(l.tab).and_then(|v| v.get_mut(g)) else {
                    return;
                };
                if let Some(i) = list.items.iter().position(|i| *i == c.id) {
                    to.item = Some(i);
                } else if list.items.len() < MOST_ITEMS {
                    let i = l.item.map_or(list.items.len(), |i| i + 1);
                    list.items.insert(i, c.id);
                    to.item = Some(i);
                }
                if let Some(t) = self.dialog28.work.tabs.get(l.tab).map(|t| t.id) {
                    self.unfold28(t, Some(g));
                }
            }
            ("removeItem", Some(g), Some(i)) if self.own_group28(l) => {
                if let Some(g) = self.groups_mut28(l.tab).and_then(|v| v.get_mut(g)) {
                    g.items.remove(i);
                    to.item = g.items.len().checked_sub(1).map(|n| i.min(n));
                }
            }
            ("removeItem", Some(g), None) => {
                if let Some(v) = self.groups_mut28(l.tab) {
                    v.remove(g);
                    to.group = v.len().checked_sub(1).map(|n| g.min(n));
                }
                self.fold_groups28(l.tab);
            }
            ("removeItem", None, _) => {
                let tabs = &mut self.dialog28.work.tabs;
                if tabs.get(l.tab).is_some_and(|t| t.id >= OWN) {
                    tabs.remove(l.tab);
                    to.tab = l.tab.min(tabs.len() - 1);
                }
            }
            ("itemUp" | "itemDown", ..) => {
                let step = |i: usize| {
                    if id == "itemUp" {
                        i.checked_sub(1)
                    } else {
                        Some(i + 1)
                    }
                };
                match (l.group, l.item) {
                    (Some(g), Some(i)) => {
                        let list = self.groups_mut28(l.tab).and_then(|v| v.get_mut(g));
                        let (Some(list), Some(j)) = (list, step(i)) else {
                            return;
                        };
                        if j < list.items.len() {
                            list.items.swap(i, j);
                            to.item = Some(j);
                        }
                    }
                    (Some(g), None) => {
                        let (Some(v), Some(j)) = (self.groups_mut28(l.tab), step(g)) else {
                            return;
                        };
                        if j < v.len() {
                            v.swap(g, j);
                            to.group = Some(j);
                        }
                        self.fold_groups28(l.tab);
                    }
                    _ => {
                        let Some(j) = step(l.tab) else { return };
                        if j < self.dialog28.work.tabs.len() {
                            self.dialog28.work.tabs.swap(l.tab, j);
                            to.tab = j;
                        }
                    }
                }
            }
            ("newTab", ..) => {
                let tabs = &self.dialog28.work.tabs;
                let mut free = OWN..OWN + 12;
                let Some(id) = free.find(|i| !tabs.iter().any(|t| t.id == *i)) else {
                    return;
                };
                let tab = Tab28 {
                    id,
                    name: self.t("pdfRound28.ownTab"),
                    shown: true,
                    groups: Some(vec![Group28 {
                        name: self.t("pdfRound28.ownGroup"),
                        ..Group28::default()
                    }]),
                };
                self.dialog28.work.tabs.insert(l.tab + 1, tab);
                self.unfold28(id, None);
                to = Line {
                    tab: l.tab + 1,
                    group: Some(0),
                    item: None,
                };
            }
            ("newGroup", ..) => {
                let name = self.t("pdfRound28.ownGroup");
                let Some(v) = self.groups_mut28(l.tab) else {
                    return;
                };
                if v.len() >= MOST_GROUPS {
                    return;
                }
                let at = l.group.map_or(v.len(), |g| g + 1);
                let group = Group28 {
                    name,
                    ..Group28::default()
                };
                v.insert(at, group);
                self.fold_groups28(l.tab);
                if let Some(t) = self.dialog28.work.tabs.get(l.tab).map(|t| t.id) {
                    self.unfold28(t, None);
                }
                to = Line {
                    tab: l.tab,
                    group: Some(at),
                    item: None,
                };
            }
            _ => return,
        }
        self.choose28(to);
    }

    /// The groups of a tab changed places: they show closed.
    fn fold_groups28(&mut self, tab: usize) {
        if let Some(id) = self.dialog28.work.tabs.get(tab).map(|t| t.id) {
            self.dialog28.open.retain(|o| o.0 != id || o.1.is_none());
        }
    }

    fn rename_form28(&self, l: Line) -> Option<Form> {
        let t = self.dialog28.work.tabs.get(l.tab)?;
        let name = match l.group {
            None => self.tab_name28(t),
            Some(g) => {
                let g = self.groups28(t).get(g).cloned()?;
                self.group28(t.id, &g, &self.all_commands28()).0
            }
        };
        let c = vec![
            label(20.0, 60.0, self.t("pdfRound28.newName")),
            edit("name", [20.0, 76.0, 340.0, 29.0], On::Always),
            button(
                "ok",
                [140.0, 124.0, 104.0, 32.0],
                self.t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [256.0, 124.0, 104.0, 32.0],
                self.t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(self.t("pdfRound28.renameTitle"), (380.0, 174.0), c);
        Some(f.with("name", Val::Text(name)).focused("name"))
    }

    /// OK of Rename.
    pub(super) fn rename28(&mut self) {
        let Some((f, Dlg::Rename28)) = self.ids25.dlg.last() else {
            return;
        };
        let name: String = f.text("name").trim().chars().take(60).collect();
        self.pop25();
        let Some(l) = self.line28() else { return };
        if name.is_empty() {
            return;
        }
        if let Some(g) = l.group {
            if let Some(g) = self.groups_mut28(l.tab).and_then(|v| v.get_mut(g)) {
                g.name = name;
            }
        } else {
            let own = self.dialog28.work.tabs.get(l.tab).cloned();
            // The app's own name is no change.
            let plain = own.map(|mut t| {
                t.name.clear();
                self.tab_name28(&t)
            });
            if let Some(t) = self.dialog28.work.tabs.get_mut(l.tab) {
                t.name = if plain.as_deref() == Some(&name) {
                    String::new()
                } else {
                    name
                };
            }
        }
        self.choose28(l);
    }

    /// The customized parts only: tabs and groups that are as the app has them go.
    fn tidy28(&self, mut c: Custom28) -> Custom28 {
        for t in &mut c.tabs {
            if t.id < OWN && t.groups.as_ref() == Some(&self.built_groups28(t.id)) {
                t.groups = None;
            }
        }
        let plain = self.all_tabs28(&Custom28::default());
        if c.tabs == plain {
            c.tabs.clear();
        }
        c
    }

    /// A file for Import was read; `true` when it was for this dialog.
    pub(super) fn file_picked28(&mut self, purpose: &str, bytes: &[u8]) -> bool {
        if purpose != "custom28" {
            return false;
        }
        if !matches!(self.ids25.dlg.last(), Some((_, Dlg::Quick27))) {
            return true;
        }
        let v = serde_json::from_slice(bytes).ok();
        let Some(mut c) = v.and_then(|v| self.read_custom28(&v)) else {
            let line = self.t("pdfRound28.badFile");
            self.tell_text25(line);
            return true;
        };
        c.tabs = self.all_tabs28(&c);
        self.dialog28.work = c;
        self.dialog28.open.clear();
        self.choose28(Line {
            tab: 0,
            group: None,
            item: None,
        });
        true
    }

    // ---- The dialog ----------------------------------------------------------------------------

    /// The dialog took an input: another category shows its commands, a tree line folds.
    pub(super) fn quick_input27(&mut self) {
        let Some((f, Dlg::Quick27)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let k = if self.dialog28.page == KEYBOARD {
            f.pick("categories").max(1) - 1
        } else {
            f.pick("category")
        };
        let part = std::mem::take(&mut f.part);
        if f.list.is_none() && k != self.dialog28.category {
            f.set("offered", Val::Pick(1));
            f.show_first("offered");
            self.dialog28.category = k;
            self.fill28(true);
            return;
        }
        if let (true, Some(l)) = (part > 0, self.line28()) {
            let Some(id) = self.dialog28.work.tabs.get(l.tab).map(|t| t.id) else {
                return;
            };
            if part == 1 {
                let open = &mut self.dialog28.open;
                match open.iter().position(|o| *o == (id, l.group)) {
                    Some(i) => drop(open.remove(i)),
                    None => open.push((id, l.group)),
                }
            } else {
                let tabs = &mut self.dialog28.work.tabs;
                // One tab stays.
                let last = tabs.iter().filter(|t| t.shown).count() == 1;
                tabs[l.tab].shown = !tabs[l.tab].shown || last;
            }
        }
        self.fill28(false);
    }

    /// Buttons of the dialog (Cancel is common to all dialogs).
    pub(super) fn quick_button27(&mut self, id: &str) {
        let Some((f, _)) = self.ids25.dlg.last() else {
            return;
        };
        let below = f.pick("below") == 1;
        match id {
            "tab" => {
                let page = f.pick("tab");
                let f = self.page28(page);
                if let Some((old, _)) = self.ids25.dlg.last_mut() {
                    let frame = old.frame;
                    *old = f;
                    old.frame = frame;
                    old.set("below", Val::Pick(usize::from(below)));
                }
                (self.dialog28.page, self.dialog28.category) = (page, 0);
                self.fill28(true);
            }
            "ok" => {
                let list = std::mem::take(&mut self.dialog28.quick);
                let work = std::mem::take(&mut self.dialog28.work);
                self.pop25();
                self.prefs6.prefs.quick_below = below;
                if list != self.quick_list27() || self.own_quick27() {
                    self.keep_quick27(list);
                } else {
                    self.touch_quick27();
                }
                let work = self.tidy28(work);
                self.keep_custom28(work);
            }
            "add" | "remove" | "up" | "down" | "reset" => self.quick_page28(id),
            "assign" => {
                let key = f.text("keys");
                if let Some(c) = self.chosen_command28().filter(|_| !key.is_empty()) {
                    self.dialog28.work.assign(c.id, &key);
                    self.clear_key28();
                }
            }
            "unassign" => {
                if let Some(c) = self.chosen_command28() {
                    self.dialog28.work.unassign(c.id);
                    self.clear_key28();
                }
            }
            "resetKeys" => {
                self.dialog28.work.keys.clear();
                self.clear_key28();
            }
            "rename" => {
                if let Some(f) = self.line28().and_then(|l| self.rename_form28(l)) {
                    self.push25(f, Dlg::Rename28);
                }
            }
            "import" => self.requests.push(ReaderRequest::PickFile {
                purpose: "custom28".into(),
                filters: vec![(self.t("pdfRound28.settingsFile"), "*.json".into())],
            }),
            "export" => {
                let c = self.tidy28(self.dialog28.work.clone());
                let bytes = serde_json::to_vec_pretty(&c.to_json()).unwrap_or_default();
                let name = format!("{}-ribbon.json", self.app_name());
                self.requests.push(ReaderRequest::SaveBytes { name, bytes });
            }
            "resetRibbon" => {
                self.dialog28.work.tabs = self.all_tabs28(&Custom28::default());
                self.dialog28.open.clear();
                self.choose28(Line {
                    tab: 0,
                    group: None,
                    item: None,
                });
            }
            other => self.ribbon_button28(other),
        }
    }

    fn clear_key28(&mut self) {
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            f.set("keys", Val::Text(String::new()));
        }
        self.fill28(false);
    }

    /// Buttons of the Quick Access page.
    fn quick_page28(&mut self, id: &str) {
        let Some((f, _)) = self.ids25.dlg.last() else {
            return;
        };
        let at = f.pick("bar");
        let chosen = self.chosen_command28();
        let usual = self.usual_list28();
        let work = &mut self.dialog28.quick;
        let n = work.len();
        let mut sel = at.min(n);
        match id {
            "add" => {
                let Some(c) = chosen else { return };
                let q = (c.id, c.icon);
                let there = work.iter().position(|w| w.0 == q.0 && *w != SEPARATOR);
                if let Some(i) = there {
                    sel = i + 1;
                } else if n < MOST {
                    // After the chosen button, else at the end.
                    let to = if at == 0 { n } else { at.min(n) };
                    work.insert(to, q);
                    sel = to + 1;
                }
            }
            "remove" if (1..=n).contains(&at) => {
                work.remove(at - 1);
                sel = at.min(n - 1);
            }
            "up" if (2..=n).contains(&at) => {
                work.swap(at - 1, at - 2);
                sel = at - 1;
            }
            "down" if at >= 1 && at < n => {
                work.swap(at - 1, at);
                sel = at + 1;
            }
            "reset" => {
                *work = usual;
                sel = 1;
            }
            _ => return,
        }
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            f.set("bar", Val::Pick(sel));
            f.show_row("bar");
        }
        self.fill28(false);
    }
}

#[cfg(test)]
#[path = "reader_custompages28_tests.rs"]
mod tests;
