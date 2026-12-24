//! Quick Access of the PDF windows (a child of `reader_window`): Save As in its menu, any
//! ribbon command as a button (More Commands: choose, order, reset) and the buttons in a row of
//! their own below the ribbon. The rows and the dialog follow the reference (black-box, 125 %).
use super::ids25::Dlg;
use super::r18::{CREATE, QUICK};
use super::{Control, Kind, ReaderRequest, ReaderWindow};
use crate::editor_form8::{button, check, combo, label, Ctl, Form, On, Val};
use crate::popup::{Choice, Menu, MenuItem};
use crate::TextMeasure;

/// Save As: off until it is ticked.
const SAVE_AS: (&str, &str, &str) = ("file.saveAs", "saveAs27", "pdfReader.saveAs");
/// Most buttons kept.
const MOST: usize = 40;

type Quick = (&'static str, &'static str);

/// State of this module.
#[derive(Debug, Default)]
pub(crate) struct Quick27 {
    /// The chosen commands in order; `None`: the usual ones that are ticked.
    list: Option<Vec<Quick>>,
    /// Where the pointer was pressed last: a command that is on the ribbon and in Quick
    /// Access opens its menu at the button that was used.
    pub(super) press: (f32, f32),
    /// The list being changed in More Commands, and the commands offered beside it.
    work: Vec<Quick>,
    offered: Vec<Quick>,
    category: usize,
    /// The buttons changed: lay the window out again.
    changed: bool,
}

impl ReaderWindow {
    /// The usual commands of this window: id, icon, name.
    fn usual27(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let mut v: Vec<_> = QUICK
            .iter()
            .map(|q| {
                if q.3 && self.profile.is_none() {
                    CREATE
                } else {
                    (q.0, q.1, q.2)
                }
            })
            .collect();
        v.insert(v.len() - 1, SAVE_AS);
        v
    }

    /// The commands ticked in the menu, or the user's own list.
    pub(super) fn quick_list27(&self) -> Vec<Quick> {
        if let Some(l) = &self.quick27.list {
            return l.clone();
        }
        let shown = self.prefs6.prefs.quick;
        QUICK
            .iter()
            .enumerate()
            .filter(|(i, _)| shown & (1 << i) != 0)
            .map(|(_, q)| {
                if q.3 && self.profile.is_none() {
                    (CREATE.0, CREATE.1)
                } else {
                    (q.0, q.1)
                }
            })
            .collect()
    }

    /// The buttons stand below the ribbon.
    pub(super) fn quick_below27(&self) -> bool {
        self.prefs6.prefs.quick_below
    }

    /// Height of the row below the ribbon (0: in the title bar).
    pub(super) fn quick_row27(&self) -> f32 {
        if self.quick_below27() && self.normal_mode18() {
            self.px(self.quick_step19() + 4.8)
        } else {
            0.0
        }
    }

    /// Lay out the buttons and the Customize button.
    pub(super) fn lay_quick27(&mut self) {
        let qs = self.px(self.quick_step19());
        let below = self.quick_row27() > 0.0;
        let (mut x, mid) = if below {
            (
                self.ox18(6.4),
                self.ribbon_end27() + self.quick_row27() / 2.0,
            )
        } else {
            (self.ox18(self.look.quick_x), self.title_mid18())
        };
        let y = (mid - qs / 2.0).round();
        let kind = |icon| {
            if below {
                Kind::Small(icon)
            } else {
                Kind::Quick(icon)
            }
        };
        for (id, icon) in self.quick18() {
            let arrow = self.px(self.quick_arrow19(id));
            self.controls.push(Control {
                id,
                kind: kind(icon),
                r: [x, y, qs + arrow, qs],
            });
            x += qs + arrow;
        }
        self.controls.push(Control {
            id: "menu.quick18",
            kind: kind("customize"),
            r: [x + self.px(9.6), y, self.px(24.0), qs],
        });
    }

    /// Customize Quick Access Toolbar.
    pub(super) fn quick_menu27(&self, r: [f32; 4]) -> Menu {
        let now = self.quick_list27();
        let item = |label: String, cmd: String, checked: bool| MenuItem {
            label,
            choice: Choice::Command(cmd),
            checked,
            dim: false,
        };
        let mut v: Vec<MenuItem> = self
            .usual27()
            .into_iter()
            .map(|(id, _, name)| {
                // The usual ones keep the numbers they have in the preferences.
                let cmd = QUICK
                    .iter()
                    .position(|q| q.0 == id || (q.3 && id == CREATE.0))
                    .map_or("quick27.saveAs".to_owned(), |i| format!("quick18.{i}"));
                let label = self.t(name).trim_end_matches(['.', '…']).to_owned();
                item(label, cmd, now.iter().any(|q| q.0 == id))
            })
            .collect();
        let n = v.len();
        v.push(item(
            self.t("pdfRound27.moreCommands"),
            "quick27.more".into(),
            false,
        ));
        let below = if self.quick_below27() {
            "pdfRound27.showAbove"
        } else {
            "pdfRound27.showBelow"
        };
        v.push(item(self.t(below), "quick27.below".into(), false));
        v.push(item(
            self.t("pdfRound18.collapseRibbon"),
            "ribbon.toggle".into(),
            self.r18.hidden,
        ));
        self.reader_menu(v, r)
            .with_decor(Vec::new(), vec![n, n + 2])
            .with_flat_checks()
    }

    /// Tick or untick a usual command.
    pub(super) fn quick_toggle27(&mut self, id: &str, m: &dyn TextMeasure) {
        let usual = self.usual27();
        let mut list = self.quick_list27();
        if let Some(i) = list.iter().position(|q| q.0 == id) {
            list.remove(i);
        } else if let Some(k) = usual.iter().position(|u| u.0 == id) {
            // Before the first command that follows it in the menu.
            let at = list
                .iter()
                .position(|q| usual[k + 1..].iter().any(|u| u.0 == q.0))
                .unwrap_or(list.len());
            list.insert(at, (usual[k].0, usual[k].1));
        }
        self.keep_quick27(list);
        self.settle_quick27(m);
    }

    /// Lay the window out again when the buttons changed.
    pub(super) fn settle_quick27(&mut self, m: &dyn TextMeasure) {
        if std::mem::take(&mut self.quick27.changed) {
            self.relayout(m);
        }
    }

    /// Whether the user has a list of their own.
    pub(super) fn own_quick27(&self) -> bool {
        self.quick27.list.is_some()
    }

    fn keep_quick27(&mut self, list: Vec<Quick>) {
        self.prefs6.prefs.quick_list = if list.is_empty() {
            // An empty bar is a choice too.
            "-".to_owned()
        } else {
            list.iter().map(|q| q.0).collect::<Vec<_>>().join(",")
        };
        self.quick27.list = Some(list);
        self.quick27.changed = true;
        self.requests
            .push(ReaderRequest::SavePreferences(self.preferences()));
    }

    /// The preferences were read: find the commands of the stored list.
    pub(super) fn load_quick27(&mut self) {
        let text = self.prefs6.prefs.quick_list.clone();
        self.quick27.list = (!text.is_empty()).then(|| {
            let all = self.commands27(None);
            text.split(',')
                .filter_map(|id| all.iter().find(|c| c.0 == id).map(|c| (c.0, c.1)))
                .take(MOST)
                .collect()
        });
    }

    /// Commands with an icon and a name: the usual ones, then those of ribbon tab `tab` (or of
    /// every tab), each once.
    fn commands27(&mut self, tab: Option<usize>) -> Vec<(&'static str, &'static str, String)> {
        let mut out: Vec<(&'static str, &'static str, String)> = Vec::new();
        if tab.is_none() {
            let usual = self.usual27();
            out.extend(usual.into_iter().map(|(a, b, k)| (a, b, self.t(k))));
        }
        let shown = self.ribbon_tab;
        for i in 0..self.tab_label_keys().len().saturating_sub(1) {
            if tab.is_some_and(|t| t != i) {
                continue;
            }
            self.ribbon_tab = i;
            for (id, kind) in self.ribbon_items() {
                let (icon, name) = match kind {
                    Kind::Big(icon, key, _) | Kind::Row(icon, key, _) if !key.is_empty() => {
                        (icon, self.t(key))
                    }
                    Kind::Big(icon, ..) | Kind::Row(icon, ..) | Kind::Small(icon) => {
                        let key = format!("pdfTip.{id}");
                        let name = self.t(&key);
                        if name == key {
                            continue;
                        }
                        (icon, name)
                    }
                    _ => continue,
                };
                if !icon.is_empty() && !out.iter().any(|c| c.0 == id) {
                    out.push((id, icon, name.replace('\n', " ")));
                }
            }
        }
        self.ribbon_tab = shown;
        out
    }

    fn name27(&mut self, id: &str) -> String {
        let all = self.commands27(None);
        all.into_iter()
            .find(|c| c.0 == id)
            .map_or_else(|| id.to_owned(), |c| c.2)
    }

    /// Commands of this module; `true` when handled.
    pub(super) fn quick_command27(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        match cmd {
            "quick27.saveAs" => self.quick_toggle27(SAVE_AS.0, m),
            "quick27.below" => {
                self.prefs6.prefs.quick_below = !self.prefs6.prefs.quick_below;
                self.requests
                    .push(ReaderRequest::SavePreferences(self.preferences()));
                self.relayout(m);
            }
            "quick27.more" => self.open_quick27(),
            _ => return false,
        }
        true
    }

    // ---- More Commands ------------------------------------------------------------------------

    fn open_quick27(&mut self) {
        self.quick27.work = self.quick_list27();
        self.quick27.category = 0;
        let t = |k: &str| self.t(k);
        let mut cats = vec![t("pdfRound27.popular"), t("pdfRound27.allCommands")];
        cats.extend(self.tab_label_keys().iter().skip(1).map(|k| t(k)));
        let list = |id, x| Ctl::ListBox {
            id,
            r: [x, 118.0, 288.0, 364.0],
            items: Vec::new(),
            on: On::Always,
        };
        let c = vec![
            label(20.0, 56.0, t("pdfRound27.chooseFrom")),
            combo("category", [20.0, 72.0, 288.0, 28.0], cats, On::Always),
            list("offered", 20.0),
            button(
                "add",
                [324.0, 240.0, 112.0, 30.0],
                t("pdfRound27.add"),
                On::IfNot("offered", 0),
            ),
            button(
                "remove",
                [324.0, 280.0, 112.0, 30.0],
                t("pdfRound27.remove"),
                On::IfNot("bar", 0),
            ),
            label(452.0, 86.0, t("pdfRound27.toolbar")),
            list("bar", 452.0),
            button(
                "up",
                [756.0, 240.0, 104.0, 30.0],
                t("pdfRound27.up"),
                On::IfNot("bar", 0),
            ),
            button(
                "down",
                [756.0, 280.0, 104.0, 30.0],
                t("pdfRound27.down"),
                On::IfNot("bar", 0),
            ),
            check("below", 20.0, 506.0, t("pdfRound27.belowCheck")),
            button(
                "reset",
                [628.0, 492.0, 112.0, 30.0],
                t("pdfRound27.reset"),
                On::Always,
            ),
            button(
                "ok",
                [644.0, 544.0, 104.0, 30.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [756.0, 544.0, 104.0, 30.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfRound27.customize"), (880.0, 590.0), c)
            .with("category", Val::Pick(0))
            .with("offered", Val::Pick(1))
            .with("bar", Val::Pick(0))
            .with("below", Val::Pick(usize::from(self.quick_below27())));
        self.push25(f, Dlg::Quick27);
        self.fill_quick27(true);
    }

    /// Write both lists into the dialog (`offered`: the left one too).
    fn fill_quick27(&mut self, offered: bool) {
        if offered {
            let list = match self.quick27.category {
                0 => {
                    let usual = self.usual27();
                    usual
                        .into_iter()
                        .map(|(a, b, k)| (a, b, self.t(k)))
                        .collect()
                }
                1 => self.commands27(None),
                k => self.commands27(Some(k - 2)),
            };
            self.quick27.offered = list.iter().map(|c| (c.0, c.1)).collect();
            let names: Vec<String> = list.into_iter().map(|c| c.2).collect();
            if let Some((f, _)) = self.ids25.dlg.last_mut() {
                f.set_items("offered", &names);
            }
        }
        let ids: Vec<&'static str> = self.quick27.work.iter().map(|q| q.0).collect();
        let names: Vec<String> = ids.into_iter().map(|id| self.name27(id)).collect();
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            f.set_items("bar", &names);
        }
    }

    /// The dialog took an input: another category shows its commands.
    pub(super) fn quick_input27(&mut self) {
        let Some((f, Dlg::Quick27)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let k = f.pick("category");
        if f.list.is_none() && k != self.quick27.category {
            f.set("offered", Val::Pick(1));
            self.quick27.category = k;
            self.fill_quick27(true);
        }
    }

    /// Buttons of the dialog (Cancel is common to all dialogs).
    pub(super) fn quick_button27(&mut self, id: &str) {
        let Some((f, _)) = self.ids25.dlg.last() else {
            return;
        };
        let (from, at) = (f.pick("offered"), f.pick("bar"));
        let below = f.pick("below") == 1;
        let work = &mut self.quick27.work;
        let n = work.len();
        let mut sel = at;
        match id {
            "add" => {
                let Some(q) = from
                    .checked_sub(1)
                    .and_then(|i| self.quick27.offered.get(i))
                else {
                    return;
                };
                if let Some(i) = work.iter().position(|w| w.0 == q.0) {
                    sel = i + 1;
                } else if n < MOST {
                    // After the chosen button, else at the end.
                    let to = if at == 0 { n } else { at.min(n) };
                    work.insert(to, *q);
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
                *work = QUICK
                    .iter()
                    .map(|q| {
                        if q.3 && self.profile.is_none() {
                            (CREATE.0, CREATE.1)
                        } else {
                            (q.0, q.1)
                        }
                    })
                    .collect();
                sel = 0;
            }
            "ok" => {
                let list = std::mem::take(work);
                self.pop25();
                self.prefs6.prefs.quick_below = below;
                self.keep_quick27(list);
                return;
            }
            _ => return,
        }
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            f.set("bar", Val::Pick(sel));
            f.show_row("bar");
        }
        self.fill_quick27(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader_tests::Fixed;
    use crate::reader_window::ReaderRequest;

    fn window() -> ReaderWindow {
        let bytes = crate::reader_tests::pdf(3);
        let doc = bo_pdfread::PdfDocument::open(bytes, bo_pdfread::standard_fonts());
        let mut w = ReaderWindow::new("en-US");
        w.handle(crate::Input::Scale(1.25), &Fixed);
        let (width, height) = (1500.0, 1102.0);
        w.handle(crate::Input::Resize { width, height }, &Fixed);
        w.open(doc.expect("pdf"), "test.pdf", None);
        w
    }

    fn ids(w: &ReaderWindow) -> Vec<&'static str> {
        w.quick18().iter().map(|q| q.0).collect()
    }

    fn stored(w: &mut ReaderWindow) -> String {
        w.take_requests()
            .into_iter()
            .filter_map(|r| match r {
                ReaderRequest::SavePreferences(s) => Some(s),
                _ => None,
            })
            .next_back()
            .expect("stored")
    }

    #[test]
    fn save_as_is_added_from_the_menu_and_kept() {
        let mut w = window();
        assert!(!ids(&w).contains(&"file.saveAs"));
        w.run_command("quick27.saveAs", &Fixed);
        let now = ids(&w);
        let k = now.iter().position(|i| *i == "file.saveAs").expect("added");
        assert_eq!(now[k - 1], "edit.redo");
        assert_eq!(now[k + 1], "menu.touch19");
        let text = stored(&mut w);
        let mut other = window();
        other.set_preferences(&text);
        assert_eq!(ids(&other), now);
        // The usual rows still tick and untick in the user's own list.
        other.run_command("quick18.2", &Fixed);
        assert!(!ids(&other).contains(&"file.print"));
        assert!(ids(&other).contains(&"file.saveAs"));
        other.run_command("quick27.saveAs", &Fixed);
        assert!(!ids(&other).contains(&"file.saveAs"));
    }

    #[test]
    fn more_commands_adds_orders_and_resets() {
        let mut w = window();
        let usual = ids(&w);
        w.run_command("quick27.more", &Fixed);
        // Every command of the View tab is offered.
        w.form25().expect("dialog").set("category", Val::Pick(4));
        w.quick_input27();
        assert!(w.quick27.offered.iter().any(|q| q.0.starts_with("view.")));
        let k = w.quick27.offered.iter().position(|q| q.0 == "view.night");
        let k = k.expect("night mode");
        w.form25().expect("dialog").set("offered", Val::Pick(k + 1));
        w.quick_button27("add");
        w.quick_button27("up");
        assert_eq!(w.quick27.work.len(), usual.len() + 1);
        assert_eq!(w.quick27.work[usual.len() - 1].0, "view.night");
        w.quick_button27("add");
        assert_eq!(w.quick27.work.len(), usual.len() + 1, "only once");
        w.quick_button27("ok");
        assert!(!w.dialog_open25());
        assert!(ids(&w).contains(&"view.night"));
        w.run_command("quick27.more", &Fixed);
        w.quick_button27("reset");
        w.quick_button27("ok");
        assert_eq!(ids(&w), usual);
    }

    #[test]
    fn below_the_ribbon_the_document_moves_down() {
        let mut w = window();
        let top = w.doc_rect[1];
        let title = w.control_rect("file.save").expect("save");
        w.run_command("quick27.below", &Fixed);
        let r = w.control_rect("file.save").expect("save");
        assert!(r[1] > title[1] + 60.0);
        assert!(r[1] + r[3] <= w.ribbon_bottom());
        assert!((w.doc_rect[1] - top - w.quick_row27()).abs() < 1.5);
        let text = stored(&mut w);
        assert!(text.contains("quickBelow=1"));
        w.run_command("quick27.below", &Fixed);
        assert!((w.doc_rect[1] - top).abs() < 0.5);
    }
}
