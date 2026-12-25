//! Quick Access of the PDF windows (a child of `reader_window`): Save As in its menu, any
//! ribbon command as a button and the buttons in a row of their own below the ribbon. The menu
//! follows the reference (black-box, 125 %); More Commands is `reader_custompages28_win`.
use super::r18::{CREATE, QUICK};
use super::{Control, Kind, ReaderRequest, ReaderWindow};
use crate::popup::{Choice, Menu, MenuItem};
use crate::TextMeasure;
use bo_render::Rgba;

/// Save As: off until it is ticked.
const SAVE_AS: (&str, &str, &str) = ("file.saveAs", "saveAs27", "pdfReader.saveAs");
/// Most buttons kept.
pub(super) const MOST: usize = 40;
/// A line between buttons.
pub(super) const SEPARATOR: Quick = ("quick.sep", "");
/// Behind the ticks of the menu (measured), its title row paler.
const TICK: Rgba = Rgba(216, 219, 229, 255);
/// BlueReader's e-mail button.
const MAIL: (&str, &str, &str) = ("share.mailOne24", "mail", "pdfReader24.mailCurrent");

pub(super) type Quick = (&'static str, &'static str);

/// State of this module.
#[derive(Debug, Default)]
pub(crate) struct Quick27 {
    /// The chosen commands in order; `None`: the usual ones that are ticked.
    list: Option<Vec<Quick>>,
    /// Where the pointer was pressed last: a command that is on the ribbon and in Quick
    /// Access opens its menu at the button that was used.
    pub(super) press: (f32, f32),
    /// The buttons changed: lay the window out again.
    changed: bool,
}

impl ReaderWindow {
    /// The usual commands of this window: id, icon, name.
    pub(super) fn usual27(&self) -> Vec<(&'static str, &'static str, &'static str)> {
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
        if self.profile.is_none() {
            // After Print, as on the reference.
            v.insert(3, MAIL);
        }
        v
    }

    /// The commands ticked in the menu, or the user's own list.
    pub(super) fn quick_list27(&self) -> Vec<Quick> {
        if let Some(l) = &self.quick27.list {
            return l.clone();
        }
        let shown = self.prefs6.prefs.quick;
        self.usual_buttons28(|i| shown & (1 << i) != 0)
    }

    /// The usual buttons whose place `on` lets through (7: BlueReader's e-mail).
    fn usual_buttons28(&self, on: impl Fn(usize) -> bool) -> Vec<Quick> {
        let mut v = Vec::new();
        for (i, q) in QUICK.iter().enumerate() {
            if on(i) {
                let own = q.3 && self.profile.is_none();
                v.push(if own {
                    (CREATE.0, CREATE.1)
                } else {
                    (q.0, q.1)
                });
            }
            // After Print, as on the reference.
            if i == 2 && self.profile.is_none() && on(QUICK.len()) {
                v.push((MAIL.0, MAIL.1));
            }
        }
        v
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
            if id == SEPARATOR.0 {
                let r = [x + self.px(4.0), y + self.px(3.0), 1.0, qs - self.px(6.0)];
                let kind = Kind::Sep;
                self.controls.push(Control { id, kind, r });
                x += self.px(9.0);
                continue;
            }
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
        let title = item(self.t("pdfRound27.customize"), String::new(), false);
        let rows = self.usual27();
        let mut v: Vec<MenuItem> = std::iter::once(title)
            .chain(rows.into_iter().map(|(id, _, name)| {
                // The usual ones keep the numbers they have in the preferences.
                let cmd = QUICK
                    .iter()
                    .position(|q| q.0 == id || (q.3 && id == CREATE.0))
                    .map_or_else(|| format!("quick27.tick.{id}"), |i| format!("quick18.{i}"));
                let label = self.t(name).trim_end_matches(['.', '…']).to_owned();
                item(label, cmd, now.iter().any(|q| q.0 == id))
            }))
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
            self.t("pdfRound28.minimizeRibbon"),
            "ribbon.toggle".into(),
            self.r18.hidden,
        ));
        self.reader_menu(v, r)
            .with_decor(Vec::new(), vec![n, n + 2])
            .with_flat_checks()
            .with_title(TICK)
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

    pub(super) fn keep_quick27(&mut self, list: Vec<Quick>) {
        self.prefs6.prefs.quick_list = if list.is_empty() {
            // An empty bar is a choice too.
            "-".to_owned()
        } else {
            list.iter().map(|q| q.0).collect::<Vec<_>>().join(",")
        };
        self.quick27.list = Some(list);
        self.touch_quick27();
    }

    /// Something of the ribbon or Quick Access changed: store it and lay the window out.
    pub(super) fn touch_quick27(&mut self) {
        self.quick27.changed = true;
        self.requests
            .push(ReaderRequest::SavePreferences(self.preferences()));
    }

    /// The buttons after Reset: every usual one.
    pub(super) fn usual_list28(&self) -> Vec<Quick> {
        self.usual_buttons28(|_| true)
    }

    /// The preferences were read: find the commands of the stored list.
    pub(super) fn load_quick27(&mut self) {
        let text = self.prefs6.prefs.quick_list.clone();
        self.quick27.list = (!text.is_empty()).then(|| {
            let all = self.all_commands28();
            let find = |id: &str| {
                if id == SEPARATOR.0 {
                    return Some(SEPARATOR);
                }
                all.iter().find(|c| c.id == id).map(|c| (c.id, c.icon))
            };
            text.split(',').filter_map(find).take(MOST).collect()
        });
    }

    /// Commands of this module; `true` when handled.
    pub(super) fn quick_command27(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        match cmd {
            "quick27.below" => {
                self.prefs6.prefs.quick_below = !self.prefs6.prefs.quick_below;
                self.requests
                    .push(ReaderRequest::SavePreferences(self.preferences()));
                self.relayout(m);
            }
            "quick27.more" => self.open_quick27(),
            _ => {
                let Some(id) = cmd.strip_prefix("quick27.tick.") else {
                    return false;
                };
                self.quick_toggle27(id, m);
            }
        }
        true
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
        w.run_command("quick27.tick.file.saveAs", &Fixed);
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
        other.run_command("quick27.tick.file.saveAs", &Fixed);
        assert!(!ids(&other).contains(&"file.saveAs"));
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
