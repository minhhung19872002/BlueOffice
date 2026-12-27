//! Elements of what the window draws by itself instead of through [`crate::dialog`] (round 31,
//! a child of `reader_window`): the Preferences, Document Properties and comment filter
//! dialogs and the File page, then the Layers and Attachments rows and the open notes.
//! Names are the words the window painted: a painter in between notes each text and its place.
use super::panels8::Hit;
use super::{Panel, ReaderWindow};
use crate::{AccessItem, AccessRole, Font, Painter, TextStyle};
use bo_render::{PathSeg, Rgba};
use std::collections::HashSet;

/// What is drawn by itself; dialogs first, as they lie over the File page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Own {
    Print,
    Prefs,
    Props,
    Filter,
    File,
}

const OWN: [Own; 5] = [Own::Print, Own::Prefs, Own::Props, Own::Filter, Own::File];

impl Own {
    fn key(self) -> &'static str {
        match self {
            Own::Print => "own:print",
            Own::Prefs => "own:prefs",
            Own::Props => "own:props",
            Own::Filter => "own:filter",
            Own::File => "own:file",
        }
    }
}

/// A text as it was painted.
#[derive(Debug, Clone)]
pub(crate) struct Said {
    text: String,
    x: f32,
    y: f32,
    st: TextStyle,
    color: Rgba,
}

/// The texts of each surface from its last painting.
#[derive(Debug, Default)]
pub(crate) struct Heard([Vec<Said>; 5]);

/// The greys of what cannot be used now (Preferences, the File page).
const OFF: [Rgba; 2] = [Rgba(175, 175, 176, 255), Rgba(0xC1, 0xC1, 0xC1, 255)];

/// Paints through and notes the texts that show.
struct Ear<'a> {
    p: &'a mut dyn Painter,
    clips: Vec<[f32; 4]>,
    said: Vec<Said>,
}

impl Ear<'_> {
    fn note(&mut self, text: &str, x: f32, y: f32, st: TextStyle, color: Rgba) {
        let line = st.size * 1.33;
        let shows = |c: &[f32; 4]| x < c[0] + c[2] && y < c[1] + c[3] && y + line > c[1];
        if !text.trim().is_empty() && self.clips.iter().all(shows) {
            let text = text.to_owned();
            self.said.push(Said {
                text,
                x,
                y,
                st,
                color,
            });
        }
    }
}

impl Painter for Ear<'_> {
    fn clear(&mut self, c: Rgba) {
        self.p.clear(c);
    }
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        // What is painted over is not read (an open list, a panel).
        if c.3 == 255 {
            self.said
                .retain(|s| !super::inside([x, y, w, h], s.x + 1.0, s.y + s.st.size * 0.665));
        }
        self.p.fill_rect(x, y, w, h, c);
    }
    fn page(&mut self, i: usize, x: i32, y: i32) {
        self.p.page(i, x, y);
    }
    fn text(&mut self, text: &str, x: f32, y: f32, st: TextStyle, c: Rgba) {
        self.note(text, x, y, st, c);
        self.p.text(text, x, y, st, c);
    }
    fn text_font(&mut self, text: &str, x: f32, y: f32, font: &Font<'_>, c: Rgba) {
        self.note(text, x, y, font.as_style(), c);
        self.p.text_font(text, x, y, font, c);
    }
    fn path(&mut self, segs: &[PathSeg], fill: Option<Rgba>, stroke: Option<(Rgba, f32)>) {
        self.p.path(segs, fill, stroke);
    }
    fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.clips.push([x, y, w, h]);
        self.p.push_clip(x, y, w, h);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
        self.p.pop_clip();
    }
    fn page_part(&mut self, i: usize, src: [f32; 4], dest: [f32; 4], opacity: f32) {
        self.p.page_part(i, src, dest, opacity);
    }
    fn page_part_rotated(&mut self, i: usize, src: [f32; 4], dest: [f32; 4], o: f32, deg: f32) {
        self.p.page_part_rotated(i, src, dest, o, deg);
    }
    fn layer_begin(&mut self, id: usize, rect: [f32; 4], key: u64) -> bool {
        self.p.layer_begin(id, rect, key)
    }
    fn layer_end(&mut self, id: usize) {
        self.p.layer_end(id);
    }
    fn raw_colours(&mut self, on: bool) {
        self.p.raw_colours(on);
    }
    fn gray_text(&mut self, on: bool) {
        self.p.gray_text(on);
    }
    fn image(&mut self, id: u64, dest: [f32; 4]) {
        self.p.image(id, dest);
    }
}

/// A place that can be clicked: its box, its command, whether it is chosen or ticked.
pub(super) struct Spot {
    pub rect: [f32; 4],
    pub id: String,
    pub role: AccessRole,
    /// Shown chosen.
    pub on: bool,
    /// It cannot be used now.
    pub off: bool,
    /// A check box: its state is told.
    pub check: bool,
    /// A box with a value: the text at its left is its name.
    pub value: bool,
    /// What to call it when nothing is written on it, and a box with a value without a text of
    /// its own at the left.
    pub or: String,
}

impl Spot {
    pub fn new(rect: [f32; 4], id: &str, role: AccessRole) -> Self {
        Self {
            rect,
            id: id.to_owned(),
            role,
            on: false,
            off: false,
            check: false,
            value: false,
            or: String::new(),
        }
    }
}

/// The words of one place: lines of one size run on, a smaller line is a remark.
fn joined(said: &[&Said]) -> String {
    let mut out = String::new();
    let mut last: Option<&Said> = None;
    for s in said {
        if let Some(l) = last {
            let same = (l.st.size - s.st.size).abs() < 0.01;
            out.push_str(if same { " " } else { ", " });
        }
        out.push_str(s.text.trim());
        last = Some(s);
    }
    out
}

fn named(label: &str, value: &str) -> String {
    format!("{}: {value}", label.trim().trim_end_matches(':'))
}

impl ReaderWindow {
    /// Paint a surface and note its words.
    pub(crate) fn heard31(
        &mut self,
        what: Own,
        p: &mut dyn Painter,
        paint: impl FnOnce(&mut Self, &mut dyn Painter),
    ) {
        let (clips, said) = (Vec::new(), Vec::new());
        let mut ear = Ear {
            p: &mut *p,
            clips,
            said,
        };
        paint(self, &mut ear);
        self.heard31.0[what as usize] = ear.said;
        // Preferences has its drop-down list over the frame and paints it itself.
        if what != Own::Prefs {
            self.paint_own_keys32(p, what);
        }
    }

    /// The surface's box, title and places; `None` when it is not open.
    fn spots31(&self, what: Own) -> Option<([f32; 4], String, Vec<Spot>)> {
        match what {
            Own::Print => {
                let (rect, spots) = self.extra.print.as_ref()?.spots33();
                let spot = |s: crate::reader_print::Spot33| {
                    let role = if s.value {
                        AccessRole::Edit
                    } else {
                        AccessRole::Button
                    };
                    let word = |k: &&str| self.t(k).trim_end_matches(':').to_owned();
                    let names = s.name.iter().map(word).collect::<Vec<_>>();
                    Spot {
                        on: s.on,
                        off: s.off,
                        check: s.check,
                        value: s.value,
                        or: names.join(", "),
                        ..Spot::new(s.rect, &s.id, role)
                    }
                };
                let spots = spots.into_iter().map(spot).collect();
                Some((rect, self.t("pdfPrint.title"), spots))
            }
            Own::Prefs => {
                let (rect, spots) = self.prefs6.dialog.as_ref()?.spots31();
                Some((rect, self.t("pdfPrefs.title"), spots))
            }
            Own::Props => {
                let (rect, spots) = self.tabs5.props.as_ref()?.spots31();
                Some((rect, self.t("pdfProps.dialog"), spots))
            }
            Own::Filter => {
                let (rect, spots) = self.panels8.filter_spots31()?;
                Some((rect, self.t("pdfPanels.filterTitle"), spots))
            }
            Own::File => {
                let b = self.tabs5.backstage.as_ref()?;
                let top = self.tabs_bottom();
                let rect = [0.0, top, self.size.0, self.size.1 - top];
                let spots = b
                    .hits
                    .iter()
                    .map(|(r, id)| self.file_spot31(b.page, *r, id));
                Some((rect, self.t("pdfReader.tabs.file"), spots.collect()))
            }
        }
    }

    /// The places of a surface with the keys of their elements.
    pub(super) fn keyed_spots31(&self, what: Own) -> Vec<(String, Spot)> {
        let spots = self.spots31(what).map(|s| s.2).unwrap_or_default();
        let mut keys = HashSet::new();
        let keyed = spots.into_iter().map(|s| {
            let mut key = format!("{}:{}", what.key(), s.id);
            while !keys.insert(key.clone()) {
                key.push('+');
            }
            (key, s)
        });
        keyed.collect()
    }

    fn file_spot31(&self, page: &str, r: [f32; 4], id: &str) -> Spot {
        let mut s = Spot::new(r, id, AccessRole::Button);
        let number = |p: &str| id.strip_prefix(p).and_then(|k| k.parse::<usize>().ok());
        if let Some(k) = number("f27.sub") {
            s.role = AccessRole::Tab;
            s.on = k == self.file27.at31().0;
        } else if let Some(k) = number("f27.pick") {
            s.on = k == self.file27.at31().1;
        } else if let Some(k) = number("f27.font") {
            // What the click shows or hides.
            s.on = !self.props28.folded31(k);
        } else if let Some(k) = number("bs.skin.") {
            s.on = k == self.prefs6.prefs.skin_light;
            s.or = format!("{} {k}", self.t("pdfA11y31.colour"));
        } else if id == "bs.skin.own" {
            s.or = self.t("pdfA11y31.ownColour");
        } else if super::file27::is_page31(id) {
            s.role = AccessRole::Tab;
            s.on = id == page;
        }
        let list = id
            .strip_prefix("f27.adv.")
            .is_some_and(|l| !l.contains('.'));
        s.value = list || id.starts_with("f27.info");
        s
    }

    /// The signing and Digital ID dialogs, the front one first.
    pub(super) fn sign_items33(&self) -> Vec<AccessItem> {
        let mut out = Vec::new();
        for (k, (f, _)) in self.ids25.dlg.iter().rev().enumerate() {
            for mut i in f.accessibility31(&|key: &str| self.t(key)) {
                i.key = format!("own:sign{k}{}", i.key.trim_start_matches("form"));
                i.enabled &= k == 0;
                out.push(i);
            }
        }
        out
    }

    /// The elements of the surfaces that are open, the topmost first.
    pub(super) fn own_items31(&self) -> Vec<AccessItem> {
        let mut out = Vec::new();
        let mut under = self.dialog31().is_some() || self.skins28.colours_open31();
        for what in OWN {
            // Printing and signing have dialogs of their own over the File page.
            under |= what == Own::File && self.covered24();
            let Some((rect, title, spots)) = self.spots31(what) else {
                continue;
            };
            let from = out.len();
            self.surface31(what, &title, &spots, &mut out);
            let (key, role) = (what.key().to_owned(), AccessRole::Window);
            out.push(AccessItem {
                key,
                name: title,
                role,
                rect,
                enabled: true,
                selected: false,
            });
            if under {
                for i in &mut out[from..] {
                    i.enabled = false;
                }
            }
            under = true;
        }
        out
    }

    /// The places of one surface in the order they were written, and the texts between them.
    fn surface31(&self, what: Own, title: &str, spots: &[Spot], out: &mut Vec<AccessItem>) {
        let said = &self.heard31.0[what as usize];
        let mid = |s: &Said| s.y + s.st.size * 0.665;
        let same_line = |a: &Said, b: &Said| (mid(a) - mid(b)).abs() < 3.0;
        // The texts of each place; the first place under a text has it.
        let mut of: Vec<Option<usize>> = said
            .iter()
            .map(|s| {
                let on = |p: &Spot| super::inside(p.rect, s.x + 1.0, mid(s));
                spots.iter().position(on)
            })
            .collect();
        let mut items: Vec<(usize, AccessItem)> = Vec::new();
        let mut keys = HashSet::new();
        for (k, spot) in spots.iter().enumerate() {
            let mine = || (0..said.len()).filter(|i| of[*i] == Some(k));
            let first = mine().next();
            let texts: Vec<&Said> = mine().map(|i| &said[i]).collect();
            let mut name = joined(&texts);
            let y = spot.rect[1] + spot.rect[3] / 2.0;
            let label = (0..said.len())
                .filter(|i| {
                    spot.value
                        && spot.or.is_empty()
                        && of[*i].is_none()
                        && (mid(&said[*i]) - y).abs() < 4.0
                })
                .filter(|i| said[*i].x < spot.rect[0])
                .max_by(|a, b| said[*a].x.total_cmp(&said[*b].x));
            if let Some(i) = label {
                name = named(&said[i].text, &name);
                of[i] = Some(k);
            } else if spot.value && !spot.or.is_empty() && !name.is_empty() {
                name = named(&spot.or, &name);
            }
            if name.is_empty() {
                name.clone_from(&spot.or);
                if spot.id == "cancel" {
                    name = self.t("pdfReader.close");
                }
            }
            if name.is_empty() {
                continue;
            }
            if spot.check {
                let state = if spot.on { "checked" } else { "unchecked" };
                name = self.state31(&name, "pdfA11y31.checkBox");
                name = self.state31(&name, &format!("pdfA11y31.{state}"));
            }
            let mut key = format!("{}:{}", what.key(), spot.id);
            while !keys.insert(key.clone()) {
                key.push('+');
            }
            items.push((
                label.or(first).unwrap_or(said.len()),
                AccessItem {
                    key,
                    name,
                    role: spot.role,
                    rect: spot.rect,
                    enabled: !spot.off,
                    selected: spot.on,
                },
            ));
        }
        // The other texts: a line is a name and its value; greyed ones are not to be used.
        let mut i = 0;
        while i < said.len() {
            let s = &said[i];
            let at = i;
            i += 1;
            if of[at].is_some() || s.text == title {
                continue;
            }
            let off = OFF.contains(&s.color);
            let mut name = s.text.trim().to_owned();
            let mut last = s;
            while let Some(n) = said.get(i).filter(|_| of[i].is_none()) {
                let alike = n.color == s.color && (n.st.size - s.st.size).abs() < 0.01;
                let under = off && alike && n.y > last.y && n.y - last.y < s.st.size * 1.7;
                if same_line(s, n) && (n.st.size - s.st.size).abs() < 0.01 {
                    name = named(&name, &n.text);
                } else if under && what == Own::File {
                    // The label of a tile, on two lines.
                    name = format!("{name} {}", n.text.trim());
                } else {
                    break;
                }
                last = n;
                i += 1;
            }
            if let Some(whole) = self.whole31(what, &name) {
                name = whole;
            }
            // A row without a value.
            let name = name.trim_end_matches(':').to_owned();
            let w = last.x - s.x + self.width_of(&last.text, last.st);
            let role = if off {
                AccessRole::Button
            } else {
                AccessRole::Edit
            };
            items.push((
                at,
                AccessItem {
                    key: format!("{}:text{at}", what.key()),
                    name,
                    role,
                    rect: [s.x, s.y, w.max(1.0), last.y - s.y + last.st.size * 1.33],
                    enabled: !off,
                    selected: false,
                },
            ));
        }
        items.sort_by_key(|i| i.0);
        out.extend(items.into_iter().map(|i| i.1));
    }

    /// A row of the Properties dialog whose value was cut to fit, whole.
    fn whole31(&self, what: Own, name: &str) -> Option<String> {
        let d = self.tabs5.props.as_ref().filter(|_| what == Own::Props)?;
        let (label, value) = name.split_once(": ")?;
        let end = value.strip_prefix('…')?;
        let rows = d.rows31().iter();
        let row = rows.clone().find(|r| r.0 == label && r.1.ends_with(end))?;
        Some(named(&row.0, &row.1))
    }

    /// The element that has the keys while one of these surfaces is open.
    pub(super) fn own_focus31(&self) -> Option<String> {
        if let Some((f, _)) = self.ids25.dlg.last() {
            let at = f.focus.map_or_else(String::new, |i| format!(":{i}"));
            return Some(format!("own:sign0{at}"));
        }
        let what = OWN.into_iter().find(|w| self.own_open31(*w))?;
        if let Some(d) = self.extra.print.as_ref().filter(|_| what == Own::Print) {
            return Some(format!("{}:{}", what.key(), d.focus33()));
        }
        if what == Own::File {
            let page = self.tabs5.backstage.as_ref()?.page;
            let on = |h: &&([f32; 4], String)| h.1 == page;
            if self.tabs5.backstage.as_ref()?.hits.iter().any(|h| on(&h)) {
                return Some(format!("{}:{page}", what.key()));
            }
        }
        if let Some(key) = self.own_key32(what) {
            return Some(key);
        }
        Some(what.key().to_owned())
    }

    pub(super) fn own_open31(&self, what: Own) -> bool {
        match what {
            Own::Print => self.extra.print.is_some(),
            Own::Prefs => self.prefs6.dialog.is_some(),
            Own::Props => self.tabs5.props.is_some(),
            Own::Filter => self.panels8.filtering31(),
            Own::File => self.tabs5.backstage.is_some(),
        }
    }

    /// Whether the File page hides an element of the window with this box.
    pub(super) fn under_file31(&self, r: [f32; 4]) -> bool {
        self.tabs5.backstage.is_some() && r[1] + r[3] / 2.0 >= self.tabs_bottom()
    }

    /// The rows and tools of the Layers and Attachments panels.
    pub(super) fn data_items31(&self, panel: Panel) -> Vec<AccessItem> {
        let Some(v) = self.view() else {
            return Vec::new();
        };
        let r = self.panel_rect;
        let item = |key, name, rect, enabled, selected| AccessItem {
            key,
            name,
            role: AccessRole::Button,
            rect,
            enabled,
            selected,
        };
        let mut out = Vec::new();
        for (id, b, on) in self.panels8.tools31() {
            let key = match *id {
                "att.open" => "open",
                "layers36.menu" | "att36.types" => "options",
                "att.save" => "save",
                "att.add" => "add",
                "att.describe" => "describe",
                "att.delete" => "delete",
                "cm.expandAll" => "expandAll",
                "cm.collapseAll" => "collapseAll",
                "cm.prev" => "previous",
                "cm.next" => "next",
                "cm.sort" => "sort",
                "cm.notes" => {
                    let name = self.t("pdfA11y31.editComment");
                    out.push(item(format!("panel:{id}"), name, *b, *on, false));
                    continue;
                }
                _ => continue,
            };
            let name = self.t(&format!("pdfPanels.{key}"));
            out.push(item(format!("panel:{id}"), name, *b, *on, false));
        }
        let (funnel, search, typed) = self.panels8.finding31();
        if panel == Panel::Comments && search[2] > 0.0 {
            let mut name = self.t("pdfPanels.search");
            if !typed.is_empty() {
                name = named(&name, typed);
            }
            let mut i = item("panel:search".into(), name, search, true, false);
            i.role = AccessRole::Edit;
            if funnel[2] > 0.0 {
                let on = self.panels8.filter != super::panels8::CommentFilter::default();
                let name = self.t("pdfPanels.filterTitle");
                out.push(item("panel:cm.filter".into(), name, funnel, true, on));
            }
            out.push(i);
        }
        let layers = match panel {
            Panel::Layers => v.doc().layers(),
            _ => Vec::new(),
        };
        let files = match panel {
            Panel::Attachments => v.doc().attachments(),
            _ => Vec::new(),
        };
        for (b, hit) in &self.panels8.rows {
            let Some(b) = super::access31::clipped(*b, r) else {
                continue;
            };
            match hit {
                Hit::Layer(g) => {
                    let Some(at) = layers.iter().position(|l| l.group == Some(*g)) else {
                        continue;
                    };
                    let l = &layers[at];
                    // A row belongs to the heading over it.
                    let head = layers[..at].iter().rev().find(|h| h.depth < l.depth);
                    let mut name = l.label.clone();
                    if let Some(h) = head.filter(|h| h.group.is_none()) {
                        name = named(&h.label, &name);
                    }
                    let state = if l.on { "shown" } else { "hidden" };
                    let name = self.state31(&name, &format!("pdfA11y31.{state}"));
                    out.push(item(format!("layer:{g}"), name, b, !l.locked, l.on));
                }
                Hit::Attachment(i) => {
                    let Some(a) = files.get(*i) else { continue };
                    let size = super::panels8::size_text(a.size);
                    let parts = [a.name.as_str(), a.description.as_str(), size.as_str()];
                    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
                    let on = self.panels8.attached31() == Some(*i);
                    out.push(item(format!("file:{i}"), parts.join(", "), b, true, on));
                }
                _ => {}
            }
        }
        out
    }

    /// The open notes over the pages, the topmost first.
    pub(super) fn note_items31(&self) -> Vec<AccessItem> {
        let mut out = Vec::new();
        for n in self.notes31() {
            let args = [
                ("author", n.author.as_str()),
                ("date", n.date.as_str()),
                ("text", n.text.as_str()),
            ];
            let name = self.strings.fmt("pdfA11y31.note", &args);
            let close = self.t("pdfA11y31.closeNote");
            let options = self.t("pdfTen.options");
            for (part, name, role, rect) in [
                ("close", close, AccessRole::Button, n.close),
                ("options", options, AccessRole::Button, n.options),
                ("text", name, AccessRole::Edit, n.body),
            ] {
                if let Some(rect) = super::access31::clipped(rect, self.doc_rect) {
                    out.push(AccessItem {
                        key: format!("note:{}.{}:{part}", n.id.0, n.id.1),
                        name,
                        role,
                        rect,
                        enabled: true,
                        selected: false,
                    });
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "reader_access32_tests.rs"]
mod tests;
