//! The user's own ribbon and keyboard shortcuts (round 28, a child of `reader_window`): tabs
//! shown, hidden, moved and renamed, tabs and groups of one's own, and other keys for commands.
//! The dialog's pages are in `reader_quick27_win` (Customize Quick Access Toolbar) and
//! `reader_custompages28_win` (Keyboard, Customize Ribbon). Kept with the preferences and
//! written to a file (JSON) by Export.
use super::{Kind, ReaderRequest, ReaderWindow};
use crate::input::Mods;
use crate::{Input, Key, TextMeasure};
use serde_json::{json, Value};

/// Ribbon tabs of the user's own are numbered from here; the app's keep their numbers whatever
/// their place.
pub(super) const OWN: usize = 40;
/// Most tabs of one's own, groups on a tab and commands in a group.
const MOST_TABS: usize = 12;
pub(super) const MOST_GROUPS: usize = 14;
pub(super) const MOST_ITEMS: usize = 24;

type Item = (&'static str, Kind);

/// Separators between customized groups.
const SEPS: [&str; MOST_GROUPS] = [
    "c28.0", "c28.1", "c28.2", "c28.3", "c28.4", "c28.5", "c28.6", "c28.7", "c28.8", "c28.9",
    "c28.10", "c28.11", "c28.12", "c28.13",
];

/// A group of a customized tab.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Group28 {
    /// One of the app's groups by its place on its tab; `None`: the user's own.
    pub from: Option<usize>,
    /// The user's name for it ("": the app's).
    pub name: String,
    /// Commands of a group of one's own.
    pub items: Vec<&'static str>,
}

/// A customized tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tab28 {
    pub id: usize,
    /// The user's name for it ("": the app's).
    pub name: String,
    pub shown: bool,
    /// Its groups; `None`: the app's as they are.
    pub groups: Option<Vec<Group28>>,
}

/// What the user changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Custom28 {
    /// The tabs in their order; empty: as the app has them.
    pub tabs: Vec<Tab28>,
    /// Commands whose keys were changed, with the keys they have now.
    pub keys: Vec<(&'static str, Vec<String>)>,
}

/// A command that can be chosen: id, icon ("" for none), name, whether it opens a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cmd28 {
    pub id: &'static str,
    pub icon: &'static str,
    pub name: String,
    pub menu: bool,
}

/// Keys the commands have before the user changes them (those with a name in the lists).
const KEYS: [(&str, &str); 21] = [
    ("file.open", "Ctrl+O"),
    ("file.save", "Ctrl+S"),
    ("file.saveAs", "Ctrl+Shift+S"),
    ("file.print", "Ctrl+P"),
    ("file.close", "Ctrl+W"),
    ("file.properties", "Ctrl+D"),
    ("bs.prefs", "Ctrl+K"),
    ("edit.undo", "Ctrl+Z"),
    ("edit.redo", "Ctrl+Y"),
    ("edit.redo", "Ctrl+Shift+Z"),
    ("edit.selectAll", "Ctrl+A"),
    ("edit.copy", "Ctrl+C"),
    ("tool.note", "Ctrl+Shift+N"),
    ("view.readMode", "Ctrl+H"),
    ("view.fullscreen", "F11"),
    ("zoom.in", "Ctrl++"),
    ("zoom.in", "Ctrl+="),
    ("zoom.out", "Ctrl+-"),
    ("zoom.actual", "Ctrl+1"),
    ("zoom.page", "Ctrl+0"),
    ("zoom.width", "Ctrl+2"),
];

/// Commands of the File page: id, icon, name.
const FILE: [(&str, &str, &str); 11] = [
    ("file.properties", "properties", "pdfMarks9.properties"),
    ("file.open", "open", "pdfReader.open"),
    ("file.save", "save", "pdfReader.save"),
    ("file.saveAs", "saveAs27", "pdfReader.saveAs"),
    ("file.print", "print", "pdfReader.print"),
    ("bs.batch", "batchPrint29", "pdfBatch.menu"),
    ("bs.share", "share29", "pdfShare.title"),
    ("bs.revert", "revert29", "pdfBackstage.revert"),
    ("file.close", "close", "pdfReader.close"),
    ("bs.prefs", "secSettings", "pdfRound28.preferences"),
    ("bs.skins", "skins29", "pdfSkins.title"),
];

/// Those BlueEditor's File page has beside them (round 29).
const FILE_EDITOR: [(&str, &str, &str); 5] = [
    ("bs.create", "createPdf", "pdfEditor.bsCreate"),
    ("bs.optimizer", "resizePages", "pdfEditor.bsOptimizer"),
    ("bs.actionWizard", "actionManage", "pdfEditor7.actionWizard"),
    ("bs.export", "export", "pdfEditor.bsExport"),
    ("bs.index", "indexFile", "pdfEditor7.index"),
];

/// Commands that are on no tab: id, icon, name.
const OTHER: [(&str, &str, &str); 15] = [
    ("search.advanced", "findKinds", "pdfSearch9.menu"),
    ("edit.undo", "undo", "pdfRound18.undo"),
    ("edit.redo", "redo", "pdfRound18.redo"),
    ("edit.copy", "copy", "pdfCtx.copy"),
    ("edit.selectAll", "selectText", "pdfCtx.selectAll"),
    ("zoom.in", "zoomPlus", "pdfCtx.zoomIn"),
    ("zoom.out", "zoomMinus", "pdfCtx.zoomOut"),
    ("zoom.actual", "actual", "pdfReader.actualSize"),
    ("zoom.page", "fit", "pdfReader.fitPage"),
    ("zoom.width", "fitWidth", "pdfReader.fitWidth"),
    ("rotate.right", "rotateRight", "pdfReader.rotateRight"),
    ("rotate.left", "rotateLeft", "pdfReader.rotateLeft"),
    ("view.prev", "prevView", "pdfTip.view.prev"),
    ("view.next", "nextView", "pdfTip.view.next"),
    ("view.fullscreen", "fullscreen", "pdfRound28.fullScreen"),
];

/// The keys of an input as they are written ("Ctrl+Shift+S"); `None` for keys that type or
/// move.
pub(super) fn key_name(input: &Input) -> Option<String> {
    let Input::Key(k, mods) = *input else {
        return None;
    };
    let key = match k {
        Key::Letter(c) if mods.ctrl && !c.is_whitespace() => c.to_uppercase().to_string(),
        Key::F(n) if n != 10 => format!("F{n}"),
        _ => return None,
    };
    let Mods { ctrl, shift, alt } = mods;
    let part = |on: bool, s: &str| if on { s.to_owned() } else { String::new() };
    Some(part(ctrl, "Ctrl+") + &part(alt, "Alt+") + &part(shift, "Shift+") + &key)
}

impl Custom28 {
    /// The keys of command `id`.
    pub(super) fn keys_of(&self, id: &str) -> Vec<String> {
        if let Some((_, k)) = self.keys.iter().find(|k| k.0 == id) {
            return k.clone();
        }
        let own = KEYS.iter().filter(|k| k.0 == id);
        own.map(|k| k.1.to_owned()).collect()
    }

    /// The command `key` runs.
    pub(super) fn command_of(&self, key: &str) -> Option<&'static str> {
        let changed = self.keys.iter().find(|k| k.1.iter().any(|a| a == key));
        let usual = || {
            let k = KEYS.iter().find(|k| k.1 == key).map(|k| k.0);
            k.filter(|id| !self.keys.iter().any(|k| k.0 == *id))
        };
        changed.map(|k| k.0).or_else(usual)
    }

    fn set_keys(&mut self, id: &'static str, keys: Vec<String>) {
        self.keys.retain(|k| k.0 != id);
        if self.keys_of(id) != keys {
            self.keys.push((id, keys));
        }
    }

    /// Give `key` to command `id`, taking it from the one that had it.
    pub(super) fn assign(&mut self, id: &'static str, key: &str) {
        while let Some(old) = self.command_of(key).filter(|old| *old != id) {
            let mut left = self.keys_of(old);
            left.retain(|k| k != key);
            self.set_keys(old, left);
        }
        let mut keys = self.keys_of(id);
        if !keys.iter().any(|k| k == key) {
            keys.insert(0, key.to_owned());
        }
        self.set_keys(id, keys);
    }

    /// Take the keys of command `id` away.
    pub(super) fn unassign(&mut self, id: &'static str) {
        self.set_keys(id, Vec::new());
    }

    pub(super) fn to_json(&self) -> Value {
        let group = |g: &Group28| json!({"from": g.from, "name": g.name, "items": g.items});
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                let groups = t.groups.as_ref();
                let groups = groups.map(|g| g.iter().map(group).collect::<Vec<_>>());
                json!({"id": t.id, "name": t.name, "shown": t.shown, "groups": groups})
            })
            .collect();
        let keys: Vec<Value> = self.keys.iter().map(|(id, k)| json!([id, k])).collect();
        json!({"tabs": tabs, "keys": keys})
    }

    /// Read what [`Self::to_json`] wrote (or a file a user picked): unknown commands, tabs and
    /// groups are left out. `None`: not such a file.
    pub(super) fn from_json(v: &Value, cmds: &[Cmd28], tabs: usize) -> Option<Self> {
        let known = |v: &Value| cmds.iter().find(|c| Some(c.id) == v.as_str()).map(|c| c.id);
        let text = |v: &Value| -> String {
            let s = v.as_str().unwrap_or("");
            s.chars().filter(|c| !c.is_control()).take(60).collect()
        };
        let number = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok());
        let mut out = Self::default();
        for t in v.get("tabs")?.as_array()? {
            let Some(id) = number(&t["id"]) else { continue };
            let own = (OWN..OWN + MOST_TABS).contains(&id);
            if !own && id >= tabs || out.tabs.iter().any(|t| t.id == id) {
                continue;
            }
            let groups = t["groups"].as_array().map(|list| {
                let mut groups: Vec<Group28> = Vec::new();
                for g in list.iter().take(MOST_GROUPS) {
                    let from = number(&g["from"]);
                    if from.is_some() && (own || groups.iter().any(|g| g.from == from)) {
                        continue;
                    }
                    let items = g["items"].as_array().map_or(&[][..], Vec::as_slice);
                    let items = items.iter().filter_map(known).take(MOST_ITEMS).collect();
                    let name = text(&g["name"]);
                    groups.push(Group28 { from, name, items });
                }
                groups
            });
            out.tabs.push(Tab28 {
                id,
                name: text(&t["name"]),
                shown: t["shown"].as_bool().unwrap_or(true),
                groups: groups.or_else(|| own.then(Vec::new)),
            });
        }
        for k in v.get("keys")?.as_array()? {
            if let (Some(id), Some(list)) = (known(&k[0]), k[1].as_array()) {
                let keys = list.iter().map(text).filter(|k| !k.is_empty()).take(6);
                let keys = keys.collect();
                out.keys.retain(|k| k.0 != id);
                out.keys.push((id, keys));
            }
        }
        Some(out)
    }
}

/// What a key does by the user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnKey28 {
    Run(&'static str),
    /// Taken away from its command.
    Taken,
}

impl ReaderWindow {
    /// The app's own tabs after File (the contextual ones too).
    pub(super) fn app_tabs28(&self) -> usize {
        self.tab_label_keys().len() - 1
    }

    /// `c`'s tabs with those it does not name at the end.
    pub(super) fn all_tabs28(&self, c: &Custom28) -> Vec<Tab28> {
        let n = self.app_tabs28();
        let known = |t: &&Tab28| t.id < n || t.id >= OWN;
        let mut out: Vec<Tab28> = c.tabs.iter().filter(known).cloned().collect();
        for id in 0..n {
            if !out.iter().any(|t| t.id == id) {
                out.push(Tab28 {
                    id,
                    name: String::new(),
                    shown: true,
                    groups: None,
                });
            }
        }
        out
    }

    pub(super) fn tab_name28(&self, t: &Tab28) -> String {
        if t.name.is_empty() {
            let keys = self.tab_label_keys();
            keys.get(t.id + 1).map_or_else(String::new, |k| self.t(k))
        } else {
            t.name.clone()
        }
    }

    /// The numbers of the tabs on the ribbon after File, in their order.
    pub(super) fn tabs28(&self) -> Vec<usize> {
        if self.custom28.tabs.is_empty() {
            return (0..self.app_tabs28()).collect();
        }
        let all = self.all_tabs28(&self.custom28);
        all.iter().filter(|t| t.shown).map(|t| t.id).collect()
    }

    /// The labels of the ribbon's tabs, File first.
    pub(super) fn tab_labels28(&self) -> Vec<String> {
        if self.custom28.tabs.is_empty() {
            return self.tab_label_keys().iter().map(|k| self.t(k)).collect();
        }
        let mut out = vec![self.t("pdfReader.tabs.file")];
        let all = self.all_tabs28(&self.custom28);
        let shown = all.iter().filter(|t| t.shown);
        out.extend(shown.map(|t| self.tab_name28(t)));
        out
    }

    /// Place of the chosen tab on the ribbon (File is 0).
    pub(super) fn tab_place28(&self) -> usize {
        let at = self.tabs28().iter().position(|t| *t == self.ribbon_tab);
        at.map_or(0, |i| i + 1)
    }

    /// The tab at place `i` of the ribbon (File is 0).
    pub(super) fn tab_at28(&self, i: usize) -> Option<usize> {
        self.tabs28().get(i.checked_sub(1)?).copied()
    }

    /// Commands of ribbon tab `tab` as the user has them.
    pub(super) fn items28(&self, tab: usize) -> Vec<Item> {
        let mine = self.custom28.tabs.iter().find(|t| t.id == tab);
        let Some(groups) = mine.and_then(|t| t.groups.as_ref()) else {
            return self.built_items(tab);
        };
        let built = if tab < OWN {
            super::fold21::group_items21(self.built_items(tab))
        } else {
            Vec::new()
        };
        let mut out: Vec<Item> = Vec::new();
        let mut n = 0;
        for g in groups {
            let items: Vec<Item> = match g.from {
                Some(i) => built.get(i).cloned().unwrap_or_default(),
                None => g.items.iter().filter_map(|id| self.item28(id)).collect(),
            };
            if items.is_empty() {
                continue;
            }
            if n > 0 {
                out.push((SEPS[n % SEPS.len()], Kind::Sep));
            }
            n += 1;
            out.extend(items);
        }
        out
    }

    /// Command `id` as a large ribbon button.
    pub(super) fn item28(&self, id: &str) -> Option<Item> {
        let named = |list: &[(&'static str, &'static str, &'static str)]| {
            let c = list.iter().find(|c| c.0 == id)?;
            Some((c.0, Kind::Big(c.1, c.2, false)))
        };
        let on_tabs = || {
            let mut all = (0..self.app_tabs28()).flat_map(|t| self.built_items(t));
            let (id, kind) = all.find(|i| i.0 == id)?;
            Some(match kind {
                Kind::Row(icon, key, menu) => (id, Kind::Big(icon, key, menu)),
                k => (id, k),
            })
        };
        on_tabs()
            .or_else(|| named(&FILE))
            .or_else(|| named(&FILE_EDITOR).filter(|_| self.profile.is_some()))
            .or_else(|| named(&OTHER))
    }

    /// The commands of the app's ribbon tab `tab`.
    pub(super) fn tab_commands28(&self, tab: usize) -> Vec<Cmd28> {
        let mut out: Vec<Cmd28> = Vec::new();
        for (id, kind) in self.built_items(tab) {
            let tip = || {
                let key = format!("pdfTip.{id}");
                Some(self.t(&key)).filter(|n| *n != key)
            };
            let (icon, name, menu) = match kind {
                Kind::Big(icon, key, menu) | Kind::Row(icon, key, menu) if !key.is_empty() => {
                    (icon, Some(self.t(key)), menu)
                }
                Kind::Big(icon, _, menu) | Kind::Row(icon, _, menu) => (icon, tip(), menu),
                Kind::Small(icon) => (icon, tip(), id.starts_with("menu.")),
                _ => continue,
            };
            if let (Some(name), false) = (name, out.iter().any(|c| c.id == id)) {
                let name = name.replace('\n', " ");
                out.push(Cmd28 {
                    id,
                    icon,
                    name,
                    menu,
                });
            }
        }
        out
    }

    fn named28(&self, list: &[(&'static str, &'static str, &'static str)]) -> Vec<Cmd28> {
        list.iter()
            .map(|(id, icon, key)| Cmd28 {
                id,
                icon,
                name: self.t(key).trim_end_matches(['.', '…']).to_owned(),
                menu: id.starts_with("menu."),
            })
            .collect()
    }

    pub(super) fn file_commands28(&self) -> Vec<Cmd28> {
        let mut v = self.named28(&FILE);
        if self.profile.is_some() {
            v.extend(self.named28(&FILE_EDITOR));
        }
        v
    }

    /// Whether `tab` comes and goes with what is open (round 29).
    pub(super) fn contextual29(&self, tab: usize) -> bool {
        let keys = self.tab_label_keys();
        keys.get(tab + 1).is_some_and(|k| {
            [
                crate::editor_folio29::TAB,
                crate::editor_combine9::TAB_KEY,
                "pdfFill.tab",
            ]
            .contains(k)
        })
    }

    /// Commands that are on no tab, and the other Quick Access ones.
    pub(super) fn other_commands28(&self) -> Vec<Cmd28> {
        let mut v = self.named28(&self.usual27());
        v.extend(self.named28(&OTHER));
        let mut out: Vec<Cmd28> = Vec::new();
        for c in v {
            if !out.iter().any(|o| o.id == c.id) && !FILE.iter().any(|f| f.0 == c.id) {
                out.push(c);
            }
        }
        out
    }

    /// Every command once.
    pub(super) fn all_commands28(&self) -> Vec<Cmd28> {
        let mut out: Vec<Cmd28> = Vec::new();
        let tabs = (0..self.app_tabs28()).flat_map(|t| self.tab_commands28(t));
        let all = self.file_commands28().into_iter().chain(tabs);
        for c in all.chain(self.other_commands28()) {
            if !out.iter().any(|o| o.id == c.id) {
                out.push(c);
            }
        }
        out
    }

    /// The preferences were read.
    pub(super) fn load_custom28(&mut self) {
        let text = self.prefs6.prefs.custom.clone();
        let c = serde_json::from_str(&text)
            .ok()
            .and_then(|v| self.read_custom28(&v));
        self.custom28 = c.unwrap_or_default();
        self.keep_tab28();
    }

    pub(super) fn read_custom28(&self, v: &Value) -> Option<Custom28> {
        Custom28::from_json(v, &self.all_commands28(), self.app_tabs28())
    }

    /// Use `c` and store it.
    pub(super) fn keep_custom28(&mut self, c: Custom28) {
        let text = if c == Custom28::default() {
            String::new()
        } else {
            c.to_json().to_string()
        };
        if text != self.prefs6.prefs.custom {
            self.prefs6.prefs.custom = text;
            let prefs = self.preferences();
            self.requests.push(ReaderRequest::SavePreferences(prefs));
        }
        self.custom28 = c;
        self.keep_tab28();
    }

    /// A tab that is hidden now is not the chosen one.
    fn keep_tab28(&mut self) {
        let shown = self.tabs28();
        if !shown.contains(&self.ribbon_tab) {
            self.ribbon_tab = shown.first().copied().unwrap_or(0);
        }
    }

    // ---- Keyboard ------------------------------------------------------------------------------

    /// What the user's keys make of `input`; `None`: as always.
    pub(crate) fn key_command28(&self, input: &Input) -> Option<OwnKey28> {
        if self.custom28.keys.is_empty() || self.menu.is_some() || self.typing28(input) {
            return None;
        }
        let key = key_name(input)?;
        let mine = self.custom28.keys.iter().find(|k| k.1.contains(&key));
        if let Some((id, _)) = mine {
            return Some(OwnKey28::Run(id));
        }
        // Its own command lost it.
        let usual = KEYS.iter().find(|k| k.1 == key)?;
        (self.custom28.command_of(&key) != Some(usual.0)).then_some(OwnKey28::Taken)
    }

    /// The clipboard, Select All and Undo keys belong to the text being typed.
    fn typing28(&self, input: &Input) -> bool {
        let text = matches!(
            input,
            Input::Key(Key::Letter('a' | 'c' | 'v' | 'x' | 'y' | 'z'), _)
        );
        text && (self.typing_note28() || self.typing_target16().is_some())
    }

    /// Run a command by its key: a menu opens at its button, or at the ribbon's left end.
    pub(crate) fn press_key28(&mut self, id: &'static str, m: &dyn TextMeasure) {
        if !self.enabled(id) {
            return;
        }
        let r = self.control_rect(id).unwrap_or_else(|| {
            let y = self.ribbon_bottom();
            [self.px(12.0), y - 1.0, self.px(32.0), 1.0]
        });
        self.commit_edit10();
        self.click(id, r, m);
    }
}

#[cfg(test)]
#[path = "reader_custom28_tests.rs"]
mod tests;
