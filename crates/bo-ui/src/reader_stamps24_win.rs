//! BlueReader round 24: Comment › Stamp as a palette of drawn stamps like the reference
//! reader's (measured at 125 %: 599 px wide, section titles on a light band, cells 137 × 40 px
//! every 144 × 69 px; sections Dynamic, Standard, Sign Here) with BlueEditor's stamp designs,
//! and the commands of Custom Stamp: create a (dynamic) stamp, manage them, a clipboard picture
//! as the stamp tool, favourites. Own and favourite stamps are kept in the preferences.
use super::{inside, ReaderRequest, ReaderWindow, Tool};
use crate::editor_form8::{button, combo, edit, label, Form, FormOut, On, Val};
use crate::editor_stamps12::{paint_stamp_cell, Own, DYNAMIC, SIGN_HERE};
use crate::{Input, Key, Painter, TextStyle};
use bo_pdfread::StampLook;
use bo_render::Rgba;

const PAL_W: f32 = 599.0;
const CELL: [f32; 2] = [137.0, 40.0];
const PITCH: [f32; 2] = [144.0, 69.0];
/// From a section title's top to its first row, and from the last row to the next title.
const HEAD_H: f32 = 43.0;
const GAP_Y: f32 = 15.0;
const TITLE_BAND: f32 = 27.0;

const GREEN: [u8; 3] = [0x1F, 0x7A, 0x4D];
const BLUE: [u8; 3] = [0x1E, 0x50, 0xB4];
const RED: [u8; 3] = [0xB8, 0x2E, 0x2E];
const COLORS: [[u8; 3]; 4] = [BLUE, GREEN, RED, [0x55, 0x55, 0x55]];

const STANDARD: [(&str, [u8; 3]); 12] = [
    ("Approved", GREEN),
    ("Void", RED),
    ("Verified", GREEN),
    ("Revised", BLUE),
    ("Reviewed", BLUE),
    ("Received", BLUE),
    ("Final", GREEN),
    ("Expired", RED),
    ("Emergency", RED),
    ("Draft", BLUE),
    ("Confidential", RED),
    ("Completed", GREEN),
];

/// The open stamp dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dlg24 {
    Create(bool),
    Manage,
}

#[derive(Default)]
pub(crate) struct Stamps24 {
    pub(crate) palette: Option<[f32; 4]>,
    hover: Option<usize>,
    /// The palette marks favourites instead of choosing a stamp.
    pick_favorites: bool,
    /// The stamp placed by the next click on the page.
    pub(crate) chosen: Option<Own>,
    dialog: Option<(Form, Dlg24)>,
    caret: bool,
}

/// A stamp in the preferences: `title|rrggbb|solid|dynamic`.
pub(crate) fn stamp_text(o: &Own) -> String {
    let [r, g, b] = o.1;
    format!(
        "{}|{r:02x}{g:02x}{b:02x}|{}|{}",
        o.0.replace(['|', '\n', '\r'], " "),
        u8::from(o.2),
        u8::from(o.3)
    )
}

pub(crate) fn stamp_from(s: &str) -> Option<Own> {
    let mut it = s.split('|');
    let title = it.next()?.trim().to_owned();
    let c = u32::from_str_radix(it.next()?, 16).ok()?.to_be_bytes();
    let own = (
        title,
        [c[1], c[2], c[3]],
        it.next()? == "1",
        it.next()? == "1",
    );
    (!own.0.is_empty()).then_some(own)
}

impl ReaderWindow {
    /// The user's own stamps and favourites, kept with the preferences (BlueEditor too, round 26).
    pub(crate) fn own_stamps26(&self) -> &[Own] {
        &self.prefs6.prefs.stamps24
    }

    pub(crate) fn fav_stamps26(&self) -> &[Own] {
        &self.prefs6.prefs.fav_stamps24
    }

    /// Change the own and favourite stamps and save them.
    pub(crate) fn change_stamps26(&mut self, f: impl FnOnce(&mut Vec<Own>, &mut Vec<Own>)) {
        let p = &mut self.prefs6.prefs;
        f(&mut p.stamps24, &mut p.fav_stamps24);
        self.save_stamps24();
    }

    /// The next clipboard picture becomes the stamp tool.
    pub(crate) fn want_clip_stamp26(&mut self) {
        self.m24.clip_stamp = true;
    }

    /// Open documents.
    pub(crate) fn tab_count26(&self) -> usize {
        self.tabs.len()
    }

    fn sections24(&self) -> Vec<(&'static str, Vec<Own>)> {
        let own = |d: &[(&'static str, [u8; 3], bool, bool)]| {
            d.iter()
                .map(|(t, c, s, y)| ((*t).to_owned(), *c, *s, *y))
                .collect::<Vec<Own>>()
        };
        let p = &self.prefs6.prefs;
        let mut v = Vec::new();
        if !p.fav_stamps24.is_empty() {
            v.push(("pdfReader24.favorites", p.fav_stamps24.clone()));
        }
        v.push(("pdfEditor12.dynamicStamps", own(&DYNAMIC)));
        let standard = STANDARD.map(|(t, c)| (t.to_owned(), c, false, false));
        v.push(("pdfEditor12.standardStamps", standard.to_vec()));
        v.push(("pdfEditor12.signHere", own(&SIGN_HERE)));
        if !p.stamps24.is_empty() {
            v.push(("pdfEditor12.customStamps", p.stamps24.clone()));
        }
        v
    }

    /// Section titles (y at 125 %) and cells (x, y at 125 %, stamp), and the height.
    #[allow(clippy::type_complexity)]
    fn palette_plan24(&self) -> (Vec<(&'static str, f32)>, Vec<([f32; 2], Own)>, f32) {
        let (mut titles, mut cells, mut y) = (Vec::new(), Vec::new(), 1.0);
        for (key, stamps) in self.sections24() {
            titles.push((key, y));
            y += HEAD_H;
            let rows = stamps.len().div_ceil(4) as f32;
            for (i, s) in stamps.into_iter().enumerate() {
                let (col, row) = ((i % 4) as f32, (i / 4) as f32);
                cells.push(([5.0 + col * PITCH[0], y + row * PITCH[1]], s));
            }
            y += rows * PITCH[1] - (PITCH[1] - CELL[1]) + GAP_Y;
        }
        (titles, cells, y)
    }

    pub(crate) fn cells24(&self) -> Vec<([f32; 4], Own)> {
        let Some(g) = self.m24.stamps.palette else {
            return Vec::new();
        };
        let s = self.scale / 1.25;
        self.palette_plan24()
            .1
            .into_iter()
            .map(|(at, own)| {
                (
                    [
                        g[0] + (at[0] * s).round(),
                        g[1] + (at[1] * s).round(),
                        (CELL[0] * s).round(),
                        (CELL[1] * s).round(),
                    ],
                    own,
                )
            })
            .collect()
    }

    /// The stamp palette and the stamp dialogs are open.
    pub(crate) fn open34(&self) -> (bool, bool) {
        let s = &self.m24.stamps;
        (s.palette.is_some(), s.dialog.is_some())
    }

    pub(crate) fn toggle_palette24(&mut self) {
        if self.m24.stamps.palette.take().is_some() {
            return;
        }
        let b = self.control_rect("menu.stamp").unwrap_or([
            self.size.0 / 2.0,
            self.px(130.0),
            10.0,
            10.0,
        ]);
        let s = self.scale / 1.25;
        let (w, h) = (
            (PAL_W * s).round(),
            (self.palette_plan24().2 * s).round().min(self.size.1),
        );
        let x = b[0].min(self.size.0 - w - 2.0).max(0.0);
        let y = (b[1] + b[3]).min((self.size.1 - h).max(0.0));
        self.m24.stamps.palette = Some([x, y, w, h]);
        self.m24.stamps.hover = None;
        self.m24.stamps.pick_favorites = false;
    }

    /// Commands of the stamps; `true` when handled.
    pub(crate) fn stamps_command24(&mut self, cmd: &str) -> bool {
        match cmd {
            "menu.stamp" | "st24.palette" => self.toggle_palette24(),
            "st24.favorites" => {
                self.m24.stamps.palette = None;
                self.toggle_palette24();
                self.m24.stamps.pick_favorites = true;
                self.status = self.t("pdfReader24.favoriteHint");
            }
            "st24.create" | "st24.createDynamic" => self.create24(cmd == "st24.createDynamic"),
            "st24.manage" => self.manage24(),
            "st24.paste" => {
                self.m24.clip_stamp = true;
                self.requests
                    .push(ReaderRequest::Command("host.clipboardImage".into()));
            }
            c if c.starts_with("tool.")
                || c.starts_with("draw.")
                || c.starts_with("fill.")
                || c.starts_with("assist.")
                || (c.starts_with("comment.") && !c.starts_with("comment.export")) =>
            {
                self.drop_stamp24();
                return false;
            }
            _ => return false,
        }
        true
    }

    fn drop_stamp24(&mut self) {
        if self.m24.stamps.chosen.take().is_some() {
            self.on.remove("menu.stamp");
            self.tool_hidden = false;
        }
    }

    fn choose24(&mut self, own: Own) {
        self.command("tool.hand", &crate::editor_window::Estimate);
        self.tool = Tool::Hand;
        self.tool_hidden = true;
        self.on.insert("menu.stamp");
        self.m24.stamps.chosen = Some(own);
        self.status = self.t("pdfComment.placeStamp");
    }

    /// A clipboard picture (a DIB) becomes the stamp tool.
    pub(crate) fn clip_stamp24(&mut self, dib: &[u8]) {
        match bo_raster::codecs::decode_dib(dib).and_then(bo_raster::rgba_to_png) {
            Some(png) => {
                self.file_picked4("stamp", &png);
            }
            None => self.status = self.t("pdfEditor.noClipboardImage"),
        }
    }

    // ---- Dialogs -------------------------------------------------------------------------------

    fn create24(&mut self, dynamic: bool) {
        let t = |k: &str| self.t(k);
        let names = |keys: &[&str]| keys.iter().map(|k| self.t(k)).collect::<Vec<_>>();
        let c = vec![
            label(24.0, 70.0, t("pdfEditor12.stampTitle")),
            edit("title", [24.0, 90.0, 405.0, 29.0], On::Always),
            label(24.0, 145.0, t("pdfEditor12.stampColor")),
            combo(
                "color",
                [130.0, 131.0, 160.0, 28.0],
                names(&[
                    "pdfEditor12.blue",
                    "pdfEditor12.green",
                    "pdfEditor12.red",
                    "pdfEditor12.grey",
                ]),
                On::Always,
            ),
            label(24.0, 185.0, t("pdfEditor12.stampStyle")),
            combo(
                "style",
                [130.0, 171.0, 160.0, 28.0],
                names(&["pdfEditor12.frame", "pdfEditor12.filled"]),
                On::Always,
            ),
            button(
                "ok",
                [243.0, 226.0, 91.0, 26.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [343.0, 226.0, 91.0, 26.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let title = t(if dynamic {
            "pdfEditor12.createDynamic"
        } else {
            "pdfEditor12.createStamp"
        });
        let f = Form::new(title, (453.0, 272.0), c)
            .with("color", Val::Pick(0))
            .with("style", Val::Pick(0))
            .focused("title");
        self.m24.stamps.dialog = Some((f, Dlg24::Create(dynamic)));
    }

    fn manage24(&mut self) {
        let t = |k: &str| self.t(k);
        let c = vec![
            label(24.0, 70.0, t("pdfEditor12.customStamps")),
            combo(
                "which",
                [24.0, 90.0, 300.0, 28.0],
                self.own_names24(),
                On::Always,
            ),
            button(
                "delete",
                [338.0, 90.0, 91.0, 28.0],
                t("pdfEditor12.delete"),
                On::Always,
            ),
            button(
                "ok",
                [343.0, 150.0, 91.0, 26.0],
                t("pdfReader.ok"),
                On::Always,
            ),
        ];
        let f =
            Form::new(t("pdfEditor12.manageStamps"), (453.0, 196.0), c).with("which", Val::Pick(0));
        self.m24.stamps.dialog = Some((f, Dlg24::Manage));
    }

    fn own_names24(&self) -> Vec<String> {
        let own = &self.prefs6.prefs.stamps24;
        own.iter().map(|s| s.0.clone()).collect()
    }

    fn save_stamps24(&mut self) {
        let text = self.preferences();
        self.requests.push(ReaderRequest::SavePreferences(text));
    }

    fn dialog_button24(&mut self, id: &str) {
        let Some((f, what)) = self.m24.stamps.dialog.as_ref() else {
            return;
        };
        match (id, *what) {
            ("ok", Dlg24::Create(dynamic)) => {
                let title = f.text("title").trim().to_owned();
                if title.is_empty() {
                    return;
                }
                let color = COLORS.get(f.pick("color")).copied().unwrap_or(BLUE);
                let own = (title, color, f.pick("style") == 1, dynamic);
                self.m24.stamps.dialog = None;
                let list = &mut self.prefs6.prefs.stamps24;
                list.retain(|s| s.0 != own.0);
                list.push(own.clone());
                self.save_stamps24();
                self.choose24(own);
            }
            ("delete", Dlg24::Manage) => {
                let k = f.pick("which");
                let p = &mut self.prefs6.prefs;
                if k < p.stamps24.len() {
                    let gone = p.stamps24.remove(k);
                    p.fav_stamps24.retain(|s| *s != gone);
                    self.save_stamps24();
                }
                let names = self.own_names24();
                if names.is_empty() {
                    self.m24.stamps.dialog = None;
                } else if let Some((f, _)) = self.m24.stamps.dialog.as_mut() {
                    f.set_items("which", &names);
                    f.set("which", Val::Pick(0));
                }
            }
            _ => self.m24.stamps.dialog = None,
        }
    }

    // ---- Input ---------------------------------------------------------------------------------

    /// Input of the dialog, the palette and the stamp being placed.
    pub(crate) fn stamps_input24(&mut self, input: &Input) -> Option<bool> {
        if let Some((f, _)) = self.m24.stamps.dialog.as_mut() {
            match input {
                Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick => {
                    return None;
                }
                Input::Blink => {
                    self.m24.stamps.caret = !self.m24.stamps.caret;
                    return Some(true);
                }
                _ => {}
            }
            let out = f.input(input);
            if let FormOut::Button(id) = out {
                self.dialog_button24(id);
            }
            return Some(out != FormOut::Kept);
        }
        if let Some(g) = self.m24.stamps.palette {
            return self.palette_input24(g, input);
        }
        let own = self.m24.stamps.chosen.clone()?;
        if self.menu.is_some() || !self.showing_doc() {
            return None;
        }
        match *input {
            Input::Key(Key::Escape, _) => {
                self.drop_stamp24();
                Some(true)
            }
            Input::Press { x, y, .. } if inside(self.doc_rect, x, y) => {
                self.place24(&own, x, y);
                Some(true)
            }
            _ => None,
        }
    }

    fn palette_input24(&mut self, g: [f32; 4], input: &Input) -> Option<bool> {
        match *input {
            Input::Move { x, y } => {
                let h = self.cells24().iter().position(|c| inside(c.0, x, y));
                let changed = h != self.m24.stamps.hover;
                self.m24.stamps.hover = h;
                Some(changed)
            }
            Input::Press { x, y, .. } => {
                let hit = self.cells24().into_iter().find(|c| inside(c.0, x, y));
                if self.m24.stamps.pick_favorites && inside(g, x, y) {
                    if let Some((_, own)) = hit {
                        let fav = &mut self.prefs6.prefs.fav_stamps24;
                        if fav.contains(&own) {
                            fav.retain(|s| *s != own);
                        } else {
                            fav.push(own);
                        }
                        self.save_stamps24();
                        self.m24.stamps.palette = None;
                        self.toggle_palette24();
                        self.m24.stamps.pick_favorites = true;
                    }
                    return Some(true);
                }
                self.m24.stamps.palette = None;
                if let Some((_, own)) = hit {
                    self.choose24(own);
                }
                Some(true)
            }
            Input::Key(Key::Escape, _) => {
                self.m24.stamps.palette = None;
                Some(true)
            }
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) => {
                self.m24.stamps.palette = None;
                None
            }
            Input::Context { x, y } if !inside(g, x, y) => {
                self.m24.stamps.palette = None;
                Some(true)
            }
            Input::Tick | Input::Blink => None,
            _ => Some(false),
        }
    }

    fn place24(&mut self, own: &Own, x: f32, y: f32) {
        let author = self.author.clone();
        let sub = if own.3 {
            let who = if author.is_empty() {
                "BlueReader"
            } else {
                author.as_str()
            };
            format!("{who}, {}", super::panels8::local_now())
        } else {
            String::new()
        };
        let look = StampLook {
            title: own.0.clone(),
            sub,
            color: own.1,
            solid: own.2,
        };
        let h = if own.3 { 36.0 } else { 28.0 };
        let Some((page, px, py)) = self.view().and_then(|v| v.window_to_doc(x, y)) else {
            return;
        };
        let Some(v) = self.view_mut() else { return };
        match v
            .doc_mut()
            .add_stamp12(page, [px, py - h / 2.0], h, &look, &author)
        {
            Ok(_) => {
                if !self.kept19("menu.stamp") {
                    self.drop_stamp24();
                }
                self.document_changed();
                self.select_new11(page);
            }
            Err(e) => self.status = e,
        }
    }

    // ---- Painting ------------------------------------------------------------------------------

    pub(crate) fn paint_stamps24(&mut self, p: &mut dyn Painter) {
        self.paint_palette24(p);
        let (win, scale, caret) = (self.size, self.scale, self.m24.stamps.caret);
        if let Some((f, _)) = self.m24.stamps.dialog.as_mut() {
            f.paint(p, win, scale, caret);
        }
    }

    fn paint_palette24(&self, p: &mut dyn Painter) {
        let Some(g) = self.m24.stamps.palette else {
            return;
        };
        let s = self.scale / 1.25;
        let q = |v: f32| (v * s).round();
        for (d, a) in [(3.0, 14u8), (2.0, 22), (1.0, 32)] {
            let shade = Rgba(0, 0, 0, a);
            p.fill_rect(
                g[0] - d,
                g[1] - d + 1.0,
                g[2] + 2.0 * d,
                g[3] + 2.0 * d,
                shade,
            );
        }
        p.fill_rect(g[0], g[1], g[2], g[3], self.look.edge);
        p.fill_rect(
            g[0] + 1.0,
            g[1] + 1.0,
            g[2] - 2.0,
            g[3] - 2.0,
            self.look.chrome,
        );
        let head = TextStyle {
            size: q(14.0),
            bold: false,
        };
        for (key, y) in self.palette_plan24().0 {
            p.fill_rect(
                g[0] + 1.0,
                g[1] + q(y),
                g[2] - 2.0,
                q(TITLE_BAND),
                self.look.nav_bg,
            );
            p.text(
                &self.t(key),
                g[0] + q(17.0),
                g[1] + q(y + 4.0),
                head,
                self.theme.text,
            );
        }
        let fav = &self.prefs6.prefs.fav_stamps24;
        for (k, (c, own)) in self.cells24().iter().enumerate() {
            if self.m24.stamps.hover == Some(k) {
                p.fill_rect(
                    c[0] - 3.0,
                    c[1] - 3.0,
                    c[2] + 6.0,
                    c[3] + 6.0,
                    self.theme.hover,
                );
            }
            paint_stamp_cell(p, *c, &own.0, own.1, own.2, own.3, s);
            if self.m24.stamps.pick_favorites && fav.contains(own) {
                let i = q(18.0);
                let (x, y) = (c[0] + c[2] - i * 0.7, c[1] - i * 0.4);
                (self.icon_fn26())(p, "starOn", x, y, i, false);
            }
        }
    }
}
