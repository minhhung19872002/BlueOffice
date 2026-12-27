//! BlueReader round 6 (a child of `reader_window`): File › Preferences and File › Batch Print.
//!
//! Preferences keeps what the reference reader's dialog offers for reading (its "Page
//! Display", "Commenting" / "Identity", "Measure" and "General" pages): the default zoom and
//! page layout of documents opened from now on, the author name of new comments, the units of
//! the measuring tools and smooth (animated) wheel scrolling. The host stores them
//! ([`ReaderRequest::SavePreferences`], `key=value` lines) and gives them back at start
//! ([`ReaderWindow::set_preferences`]).
//!
//! Batch Print prints several open documents with one Print dialog: a list of the open
//! documents to tick, then the usual dialog; the host prints every ticked document with its
//! settings (all pages of each).
use super::{inside, ReaderRequest, ReaderWindow};
use crate::dialog::{Dialog, DialogButton, DialogKind};
use crate::popup::{Choice, MenuItem};
use crate::reader_view::{Fit, Layout};
use crate::{Input, Key, Painter, TextMeasure};
use bo_render::Rgba;

/// Default zoom choices: label key, value (`auto` keeps the document's own fit).
const ZOOMS: [(&str, &str); 9] = [
    ("pdfPrefs.auto", "auto"),
    ("pdfReader.actualSize", "actual"),
    ("pdfReader.fitPage", "page"),
    ("pdfReader.fitWidth", "width"),
    ("", "50"),
    ("", "75"),
    ("", "125"),
    ("", "150"),
    ("", "200"),
];
/// Page layouts: label key, value.
const LAYOUTS: [(&str, &str); 5] = [
    ("pdfPrefs.auto", "auto"),
    ("pdfPrefs.single", "single"),
    ("pdfPrefs.continuous", "continuous"),
    ("pdfPrefs.facing", "facing"),
    ("pdfPrefs.continuousFacing", "continuousFacing"),
];
/// Measuring units: label key, value, points per unit.
pub(crate) const UNITS: [(&str, &str, f32); 5] = [
    ("pdfPrefs.inch", "in", 72.0),
    ("pdfPrefs.mm", "mm", 72.0 / 25.4),
    ("pdfPrefs.cm", "cm", 72.0 / 2.54),
    ("pdfPrefs.point", "pt", 1.0),
    ("pdfPrefs.pica", "pc", 12.0),
];

/// History › documents kept in the recent list (round 12).
pub(crate) const HISTORY: [usize; 5] = [5, 10, 15, 20, 30];
/// Speech › reading speeds: label key, SAPI rate (−10…10).
pub(crate) const RATES: [(&str, i32); 5] = [
    ("pdfPrefs12.rateSlowest", -6),
    ("pdfPrefs12.rateSlow", -3),
    ("pdfPrefs12.rateNormal", 0),
    ("pdfPrefs12.rateFast", 3),
    ("pdfPrefs12.rateFastest", 6),
];

/// The preferences.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Prefs {
    /// Index into [`ZOOMS`].
    pub zoom: usize,
    /// Index into [`LAYOUTS`].
    pub layout: usize,
    /// Author of new comments (empty: the Windows user name).
    pub author: String,
    /// Index into [`UNITS`].
    pub units: usize,
    /// Animate wheel scrolling.
    pub smooth: bool,
    /// Window skin (index into `skins8::SKINS`).
    pub skin: usize,
    /// Round 12. Forms › Highlight all fields (on, like the reference).
    pub forms_highlight: bool,
    /// Full Screen › Escape key exits; a left click turns to the next page, a right click
    /// to the previous one.
    pub fs_escape: bool,
    pub fs_click: bool,
    /// History › index into [`HISTORY`].
    pub history: usize,
    /// Search › whole words only, case-sensitive (the search box starts with them).
    pub search_whole: bool,
    pub search_case: bool,
    /// Speech › index into [`RATES`].
    pub speech_rate: usize,
    /// Round 18. Commands shown in the title bar's quick access (one bit each).
    pub quick: u8,
    /// Round 27. The user's own list of quick access commands (ids; empty: `quick`), and
    /// whether they stand below the ribbon.
    pub quick_list: String,
    pub quick_below: bool,
    /// Round 28. The user's ribbon and keys (JSON, `reader_custom28_win`; empty: none).
    pub custom: String,
    /// Round 28. The skin of the light mode, and whether Windows' setting chooses the mode.
    pub skin_light: usize,
    pub skin_system: bool,
    /// Round 29: the user's own colour of the light mode.
    pub skin_own: [u8; 3],
    /// Round 19. More room between controls, for fingers.
    pub touch: bool,
    /// BlueEditor round 17. Organize › Rearrange asks before it moves the pages.
    pub ask_rearrange: bool,
    /// Round 38. Asks whether to show the hidden layer that found words are on.
    pub ask_veiled: bool,
    /// Every place a search found is marked, not only the one it is at.
    pub find_all: bool,
    /// Every start of the app has a window of its own (round 32).
    pub multi: bool,
    /// Round 24: the user's own stamps and the favourites of the stamp palette.
    pub stamps24: Vec<crate::editor_stamps12::Own>,
    pub fav_stamps24: Vec<crate::editor_stamps12::Own>,
    /// BlueEditor round 20. Accessibility › Setup Assistant and Reading Option.
    pub access: Access20,
    /// The page last seen of documents, the latest first.
    pub places: Vec<(String, usize)>,
}

/// What Setup Assistant and Reading Option set: Read Aloud's order and range, and how a
/// document is shown when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Access20 {
    /// 0 the order the layout implies, 1 left to right and top to bottom, 2 the order the
    /// content is drawn in.
    pub order: usize,
    /// Read in that order also when the document has tags.
    pub over_tags: bool,
    /// Read the whole document, not only the pages shown.
    pub whole: bool,
    /// …but only the pages shown when it has at least `large` pages.
    pub large_visible: bool,
    pub large: usize,
    /// Index into [`LAYOUTS`] and [`ZOOMS`] for documents opened from now on.
    pub layout: usize,
    pub zoom: usize,
    /// Pages in high contrast, and the colours: index into [`PAIRS`].
    pub dark: bool,
    pub pair: usize,
    /// Tints of form fields and of those that have to be filled in: index into [`TINTS`].
    pub tint: usize,
    pub required: usize,
    /// A document opens again at the page last seen.
    pub reopen: bool,
    /// Round 24. Page text with smoothed edges; the text cursor in pages; reading aloud a
    /// document without tags asks for the options first.
    pub smooth_text: bool,
    pub caret: bool,
    pub ask_untagged: bool,
}

/// Sheet and text of the high contrast pairs. The text colours are a shade off the pure ones,
/// so that text stands apart from areas a document paints in them.
pub(crate) const PAIRS: [(Rgba, Rgba); 4] = [
    (Rgba(0, 0, 0, 255), Rgba(254, 254, 254, 255)),
    (Rgba(0, 0, 0, 255), Rgba(255, 255, 64, 255)),
    (Rgba(0, 0, 0, 255), Rgba(64, 255, 64, 255)),
    (Rgba(255, 255, 255, 255), Rgba(1, 1, 1, 255)),
];

/// Tints of form fields; the first is the one of a new installation.
pub(crate) const TINTS: [Rgba; 6] = [
    super::fill11::FIELD_TINT,
    Rgba(255, 255, 255, 255),
    Rgba(255, 249, 196, 255),
    Rgba(212, 241, 214, 255),
    Rgba(255, 218, 222, 255),
    Rgba(225, 225, 225, 255),
];

/// Documents whose last page is kept.
const PLACES: usize = 100;

impl Default for Access20 {
    fn default() -> Self {
        Self {
            order: 0,
            over_tags: false,
            whole: true,
            large_visible: true,
            large: 50,
            layout: 0,
            zoom: 0,
            dark: false,
            pair: 0,
            tint: 0,
            required: 0,
            reopen: true,
            smooth_text: true,
            caret: false,
            ask_untagged: false,
        }
    }
}

impl Access20 {
    fn to_text(&self) -> String {
        format!(
            "accOrder={}\naccOverTags={}\naccWhole={}\naccLargeVisible={}\naccLarge={}\naccLayout={}\naccZoom={}\naccDark={}\naccPair={}\naccTint={}\naccRequired={}\naccReopen={}\naccRough={}\naccCaret={}\naccAskUntagged={}\n",
            self.order,
            u8::from(self.over_tags),
            u8::from(self.whole),
            u8::from(self.large_visible),
            self.large,
            LAYOUTS[self.layout.min(LAYOUTS.len() - 1)].1,
            ZOOMS[self.zoom.min(ZOOMS.len() - 1)].1,
            u8::from(self.dark),
            self.pair,
            self.tint,
            self.required,
            u8::from(self.reopen),
            u8::from(!self.smooth_text),
            u8::from(self.caret),
            u8::from(self.ask_untagged)
        )
    }

    fn read(&mut self, key: &str, v: &str) {
        match key {
            "accOrder" => self.order = v.parse().unwrap_or(0).min(2),
            "accOverTags" => self.over_tags = v == "1",
            "accWhole" => self.whole = v != "0",
            "accLargeVisible" => self.large_visible = v != "0",
            "accLarge" => self.large = v.parse().unwrap_or(50).clamp(1, 9999),
            "accLayout" => self.layout = LAYOUTS.iter().position(|z| z.1 == v).unwrap_or(0),
            "accZoom" => self.zoom = ZOOMS.iter().position(|z| z.1 == v).unwrap_or(0),
            "accDark" => self.dark = v == "1",
            "accPair" => self.pair = v.parse().unwrap_or(0).min(PAIRS.len() - 1),
            "accTint" => self.tint = v.parse().unwrap_or(0).min(TINTS.len() - 1),
            "accRequired" => self.required = v.parse().unwrap_or(0).min(TINTS.len() - 1),
            "accReopen" => self.reopen = v != "0",
            "accRough" => self.smooth_text = v != "1",
            "accCaret" => self.caret = v == "1",
            "accAskUntagged" => self.ask_untagged = v == "1",
            _ => {}
        }
    }

    /// Whether Read Aloud reads all of a document of `pages` pages.
    pub(crate) fn reads_all(&self, pages: usize) -> bool {
        self.whole && !(self.large_visible && pages >= self.large)
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            zoom: 0,
            layout: 0,
            author: String::new(),
            units: 0,
            smooth: false,
            skin: 0,
            forms_highlight: true,
            fs_escape: true,
            fs_click: true,
            history: 3,
            search_whole: false,
            search_case: false,
            speech_rate: 2,
            quick: u8::MAX,
            quick_list: String::new(),
            quick_below: false,
            custom: String::new(),
            skin_light: 0,
            skin_system: false,
            skin_own: [74, 128, 196],
            touch: false,
            ask_rearrange: true,
            ask_veiled: true,
            find_all: false,
            multi: false,
            stamps24: Vec::new(),
            fav_stamps24: Vec::new(),
            access: Access20::default(),
            places: Vec::new(),
        }
    }
}

impl Prefs {
    /// `key=value` lines.
    pub(crate) fn to_text(&self) -> String {
        format!(
            "zoom={}\nlayout={}\nauthor={}\nunits={}\nsmooth={}\n",
            ZOOMS[self.zoom].1,
            LAYOUTS[self.layout].1,
            self.author.replace(['\n', '\r'], " "),
            UNITS[self.units].1,
            u8::from(self.smooth)
        ) + &format!(
            "skin={}
",
            self.skin
        ) + &format!(
            "formsHighlight={}\nfsEscape={}\nfsClick={}\nhistory={}\nsearchWhole={}\nsearchCase={}\nspeechRate={}\nquick={}\ntouch={}\naskRearrange={}\nmultiInstance={}\n",
            u8::from(self.forms_highlight),
            u8::from(self.fs_escape),
            u8::from(self.fs_click),
            HISTORY[self.history.min(HISTORY.len() - 1)],
            u8::from(self.search_whole),
            u8::from(self.search_case),
            RATES[self.speech_rate.min(RATES.len() - 1)].1,
            self.quick,
            u8::from(self.touch),
            u8::from(self.ask_rearrange),
            u8::from(self.multi)
        ) + &format!(
            "askVeiled={}\nfindAll={}\n",
            u8::from(self.ask_veiled),
            u8::from(self.find_all)
        ) + &format!(
            "quickList={}\nquickBelow={}\ncustom28={}\nskinLight={}\nskinSystem={}\nskinOwn={}\n",
            self.quick_list,
            u8::from(self.quick_below),
            self.custom,
            self.skin_light,
            u8::from(self.skin_system),
            self.skin_own.map(|c| format!("{c:02X}")).concat()
        ) + &self.access.to_text()
            + &self.places_text()
            + &self.stamps_text24()
    }

    /// The user's own stamps and the favourites (round 24).
    fn stamps_text24(&self) -> String {
        let line = |k: &'static str| {
            move |s: &crate::editor_stamps12::Own| {
                format!("{k}={}\n", super::stamps24::stamp_text(s))
            }
        };
        let own = self.stamps24.iter().map(line("stamp"));
        own.chain(self.fav_stamps24.iter().map(line("favStamp")))
            .collect()
    }

    fn places_text(&self) -> String {
        let line = |(path, page): &(String, usize)| format!("lastPage={page}|{path}\n");
        self.places.iter().map(line).collect()
    }

    /// Read `key=value` lines; unknown keys and values keep the defaults.
    pub(crate) fn from_text(s: &str) -> Self {
        let mut p = Self::default();
        for line in s.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "stamp" => p.stamps24.extend(super::stamps24::stamp_from(v)),
                "favStamp" => p.fav_stamps24.extend(super::stamps24::stamp_from(v)),
                "zoom" => p.zoom = ZOOMS.iter().position(|z| z.1 == v).unwrap_or(0),
                "layout" => p.layout = LAYOUTS.iter().position(|z| z.1 == v).unwrap_or(0),
                "author" => p.author = v.to_owned(),
                "units" => p.units = UNITS.iter().position(|z| z.1 == v).unwrap_or(0),
                "smooth" => p.smooth = v == "1",
                "skin" => {
                    p.skin = v.parse().unwrap_or(0);
                    // Earlier versions kept the skin alone.
                    p.skin_light = if p.skin == super::dark9::DARK {
                        0
                    } else {
                        p.skin
                    };
                }
                "skinLight" => p.skin_light = v.parse().unwrap_or(0),
                "skinSystem" => p.skin_system = v == "1",
                "skinOwn" => {
                    let part = |k: usize| u8::from_str_radix(v.get(k..k + 2)?, 16).ok();
                    if let (Some(r), Some(g), Some(b)) = (part(0), part(2), part(4)) {
                        p.skin_own = [r, g, b];
                    }
                }
                "formsHighlight" => p.forms_highlight = v != "0",
                "fsEscape" => p.fs_escape = v != "0",
                "fsClick" => p.fs_click = v != "0",
                "history" => {
                    let n: usize = v.parse().unwrap_or(20);
                    p.history = HISTORY.iter().position(|h| *h == n).unwrap_or(3);
                }
                "searchWhole" => p.search_whole = v == "1",
                "searchCase" => p.search_case = v == "1",
                "quick" => p.quick = v.parse().unwrap_or(u8::MAX),
                "quickList" => p.quick_list = v.to_owned(),
                "quickBelow" => p.quick_below = v == "1",
                "custom28" => p.custom = v.to_owned(),
                "touch" => p.touch = v == "1",
                "askRearrange" => p.ask_rearrange = v != "0",
                "askVeiled" => p.ask_veiled = v != "0",
                "findAll" => p.find_all = v == "1",
                "multiInstance" => p.multi = v == "1",
                "speechRate" => {
                    let r: i32 = v.parse().unwrap_or(0);
                    p.speech_rate = RATES.iter().position(|x| x.1 == r).unwrap_or(2);
                }
                "lastPage" => {
                    let place = v.split_once('|');
                    let place = place.and_then(|(n, f)| Some((f.to_owned(), n.parse().ok()?)));
                    p.places.extend(place.filter(|_| p.places.len() < PLACES));
                }
                k => p.access.read(k, v),
            }
        }
        p
    }
}

/// The open Preferences dialog.
#[derive(Debug)]
pub(crate) struct PrefsDialog {
    /// Values being edited (applied by OK).
    edit: Prefs,
    /// Category shown.
    pub(super) page: usize,
    rect: [f32; 4],
    pub(super) hits: Vec<([f32; 4], String)>,
}

impl PrefsDialog {
    /// Its box and places for assistive technology.
    pub(super) fn spots31(&self) -> ([f32; 4], Vec<super::access32::Spot>) {
        let spots = self.hits.iter().map(|(r, id)| {
            let mut s = super::access32::Spot::new(*r, id, crate::AccessRole::Button);
            if let Some(k) = id.strip_prefix("page.") {
                s.role = crate::AccessRole::Tab;
                s.on = k.parse() == Ok(self.page);
            } else if CHECKS.contains(&id.as_str()) {
                s.check = true;
                s.on = check_mut(&mut self.edit.clone(), id).is_some_and(|c| *c);
            }
            let values = ["zoom", "layout", "units", "history", "speechRate", "author"];
            s.value = values.contains(&id.as_str());
            s
        });
        (self.rect, spots.collect())
    }
}

/// State of the round 6 File additions.
#[derive(Default)]
pub(crate) struct Prefs6 {
    pub prefs: Prefs,
    pub dialog: Option<PrefsDialog>,
    /// Batch Print: the list of documents to tick.
    pub batch_ask: Option<Dialog>,
    /// Documents (tab indices) the next Print dialog prints.
    pub batch: Vec<usize>,
    /// Wheel scrolling still to animate (device pixels).
    pub pending: f32,
    /// Asking the author name.
    pub author_ask: Option<Dialog>,
    /// Insert Text: the next click on text places a caret.
    pub caret: bool,
    /// Asking the text to insert at: page, caret box (view points).
    pub caret_ask: Option<(Dialog, usize, [f32; 4])>,
}

/// Colour of Insert Text carets.
const CARET: [u8; 3] = [0, 85, 220];

// Round 12: the dialog's categories, groups and painting, like the reference's.
#[path = "reader_prefs12_win.rs"]
mod prefs12;
/// The category the dialog opens on.
const FIRST_PAGE: usize = prefs12::FIRST;
/// Rows drawn as check boxes.
const CHECKS: [&str; 10] = [
    "oMultiInstance",
    "restoreView",
    "oSmoothText",
    "showCaret",
    "smooth",
    "formsHighlight",
    "fsEscape",
    "fsClick",
    "searchWhole",
    "searchCase",
];

/// The check box of row `id`.
fn check_mut<'a>(p: &'a mut Prefs, id: &str) -> Option<&'a mut bool> {
    Some(match id {
        "restoreView" => &mut p.access.reopen,
        "oMultiInstance" => &mut p.multi,
        "oSmoothText" => &mut p.access.smooth_text,
        "showCaret" => &mut p.access.caret,
        "smooth" => &mut p.smooth,
        "formsHighlight" => &mut p.forms_highlight,
        "fsEscape" => &mut p.fs_escape,
        "fsClick" => &mut p.fs_click,
        "searchWhole" => &mut p.search_whole,
        "searchCase" => &mut p.search_case,
        _ => return None,
    })
}

impl ReaderWindow {
    /// Preferences stored by the host (`key=value` lines).
    pub fn set_preferences(&mut self, text: &str) {
        self.prefs6.prefs = Prefs::from_text(text);
        self.load_quick27();
        self.load_custom28();
        self.apply_author();
        self.apply_skin(self.prefs6.prefs.skin);
        self.follow_system28();
        self.apply_prefs12();
    }

    /// Round 12's preferences that set the window's state: field highlight, the search box's
    /// options, the reading speed, the length of the recent list (BlueReader only).
    fn apply_prefs12(&mut self) {
        if self.profile.is_some() {
            return;
        }
        let p = self.prefs6.prefs.clone();
        self.tabs4.highlight_fields = p.forms_highlight;
        self.set_find_options8(p.search_case, p.search_whole);
        self.view4.rate = RATES[p.speech_rate.min(RATES.len() - 1)].1;
        let cap = self.history_cap6();
        self.recent.truncate(cap);
    }

    /// Most documents in the recent list (History preference; 12 in windows built on this).
    pub(crate) fn history_cap6(&self) -> usize {
        if self.profile.is_some() {
            12
        } else {
            HISTORY[self.prefs6.prefs.history.min(HISTORY.len() - 1)]
        }
    }

    /// Full Screen preferences: Escape exits, clicks turn pages.
    pub(crate) fn full_screen_prefs6(&self) -> (bool, bool) {
        let p = &self.prefs6.prefs;
        (p.fs_escape, p.fs_click)
    }

    /// The preferences as stored (`key=value` lines).
    pub fn preferences(&self) -> String {
        self.prefs6.prefs.to_text()
    }

    /// Documents (tab indices) a Batch Print prints; empty for a normal print. Taken once.
    pub fn take_batch(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.prefs6.batch)
    }

    /// Document of tab `i`.
    pub fn view_at_mut(&mut self, i: usize) -> Option<&mut crate::reader_view::ReaderView> {
        self.tabs.get_mut(i).map(|t| &mut t.view)
    }

    /// Name of tab `i`.
    pub fn tab_name(&self, i: usize) -> Option<&str> {
        self.tabs.get(i).map(|t| t.name.as_str())
    }

    fn apply_author(&mut self) {
        if self.profile.is_none() {
            let a = self.prefs6.prefs.author.trim();
            self.author = if a.is_empty() {
                std::env::var("USERNAME").unwrap_or_else(|_| "BlueReader".into())
            } else {
                a.to_owned()
            };
        }
    }

    /// A new document view takes the default zoom and layout (BlueReader only).
    pub(crate) fn apply_view_prefs(&mut self) {
        if self.profile.is_some() {
            return;
        }
        let (zoom, layout) = (self.prefs6.prefs.zoom, self.prefs6.prefs.layout);
        self.view_as6(zoom, layout);
    }

    /// Show the active document in zoom `zoom` of [`ZOOMS`] and layout `layout` of
    /// [`LAYOUTS`] (0: as it is).
    fn view_as6(&mut self, zoom: usize, layout: usize) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        match LAYOUTS[layout].1 {
            "single" => t.view.set_layout(Layout::Single),
            "continuous" => t.view.set_layout(Layout::Continuous),
            "facing" => t.view.set_layout(Layout::Facing),
            "continuousFacing" => t.view.set_layout(Layout::ContinuousFacing),
            _ => {}
        }
        match ZOOMS[zoom].1 {
            "auto" => {}
            "actual" => t.view.set_zoom(1.0),
            "page" => t.view.set_fit(Fit::Page),
            "width" => t.view.set_fit(Fit::Width),
            v => {
                if let Ok(n) = v.parse::<f32>() {
                    t.view.set_zoom(n / 100.0);
                }
            }
        }
    }

    /// The open document in the layout, zoom and colours just chosen.
    pub(crate) fn show_as20(&mut self) {
        let a = &self.prefs6.prefs.access;
        let (zoom, layout) = (a.zoom, a.layout);
        self.view_as6(zoom, layout);
        self.sync_colours20();
    }

    /// Setup Assistant's choices on the document just opened.
    pub(crate) fn apply_access20(&mut self) {
        let a = self.prefs6.prefs.access.clone();
        self.view_as6(a.zoom, a.layout);
        let path = self.tabs.get(self.active).and_then(|t| t.path.as_ref());
        let path = path.map(|p| p.to_string_lossy().into_owned());
        let place = self.prefs6.prefs.places.iter();
        let place = place.clone().find(|p| Some(&p.0) == path.as_ref());
        if let Some(page) = place.filter(|_| a.reopen).map(|p| p.1) {
            if let Some(v) = self.view_mut() {
                v.go_to(page, None);
            }
        }
        self.sync_colours20();
    }

    /// Tint of highlighted form fields.
    pub(crate) fn tint20(&self) -> Rgba {
        TINTS[self.prefs6.prefs.access.tint.min(TINTS.len() - 1)]
    }

    /// High contrast and the tint of required fields in every open document.
    pub(crate) fn sync_colours20(&mut self) {
        let a = &self.prefs6.prefs.access;
        let colors = a.dark.then(|| PAIRS[a.pair.min(PAIRS.len() - 1)]);
        let required = TINTS[a.required.min(TINTS.len() - 1)];
        for t in &mut self.tabs {
            t.view.set_contrast(colors);
            t.view.set_required_tint(Some(required));
        }
    }

    /// Remember the page shown of tab `i`; true when there is something new to store.
    pub(crate) fn keep_place20(&mut self, i: usize) -> bool {
        let Some((path, page)) = self.tabs.get(i).and_then(|t| {
            let path = t.path.as_ref()?.to_string_lossy().into_owned();
            Some((path, t.view.current_page()))
        }) else {
            return false;
        };
        let p = &mut self.prefs6.prefs;
        if !p.access.reopen || path.contains('\n') {
            return false;
        }
        let old = p.places.iter().find(|x| x.0 == path).map(|x| x.1);
        if old.unwrap_or(0) == page {
            return false;
        }
        p.places.retain(|x| x.0 != path);
        if page > 0 {
            p.places.insert(0, (path, page));
            p.places.truncate(PLACES);
        }
        true
    }

    /// Setup Assistant's and Reading Option's choices.
    pub(crate) fn access20(&self) -> &Access20 {
        &self.prefs6.prefs.access
    }

    /// Whether form fields are highlighted when the program starts.
    pub(crate) fn fields_highlighted20(&self) -> bool {
        self.prefs6.prefs.forms_highlight
    }

    /// Keep new choices; the host stores them.
    pub(crate) fn set_access20(&mut self, a: Access20, highlight: bool) -> ReaderRequest {
        if !a.reopen {
            self.prefs6.prefs.places.clear();
        }
        if a.smooth_text != self.prefs6.prefs.access.smooth_text {
            for t in &mut self.tabs {
                t.view.redraw_pages();
            }
        }
        self.prefs6.prefs.access = a;
        self.prefs6.prefs.forms_highlight = highlight;
        self.tabs4.highlight_fields = highlight;
        ReaderRequest::SavePreferences(self.preferences())
    }

    /// Names of the zooms and page layouts to choose from.
    pub(crate) fn view_choices20(&self) -> (Vec<String>, Vec<String>) {
        let name = |k: &(&str, &str)| {
            if k.0.is_empty() {
                format!("{}%", k.1)
            } else {
                self.t(k.0)
            }
        };
        (
            ZOOMS.iter().map(name).collect(),
            LAYOUTS.iter().map(name).collect(),
        )
    }

    /// A distance, perimeter or area label in the chosen unit (the measuring tools).
    pub(crate) fn unit_label(&self, shape: &bo_pdfread::Shape) -> Option<String> {
        bo_pdfread::measure_label_in(shape, &self.measure_unit())
    }

    /// The measuring unit of the preferences (BlueEditor's window: inches), used for the
    /// labels while measuring and for the `/Measure` of saved measurements (§12.9).
    pub(crate) fn measure_unit(&self) -> bo_pdfread::MeasureUnit {
        if self.profile.is_none() {
            let (_, u, k) = UNITS[self.prefs6.prefs.units.min(UNITS.len() - 1)];
            bo_pdfread::MeasureUnit::new(u, k)
        } else {
            bo_pdfread::MeasureUnit::default()
        }
    }

    /// Wheel over the document: animated when smooth scrolling is on; `true` when taken.
    pub(crate) fn smooth_wheel(&mut self, dy: f32) -> bool {
        if !self.prefs6.prefs.smooth || self.profile.is_some() {
            return false;
        }
        self.prefs6.pending += dy;
        true
    }

    /// One animation frame of smooth scrolling; `true` while it moves.
    pub(crate) fn step_smooth(&mut self) -> bool {
        let pend = self.prefs6.pending;
        if pend.abs() < 0.5 {
            self.prefs6.pending = 0.0;
            return false;
        }
        // About 40 % of what is left per frame: a notch settles in ~100 ms at 60 Hz.
        let step = if pend.abs() <= 2.0 { pend } else { pend * 0.4 };
        self.prefs6.pending -= step;
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.view.scroll_by(0.0, step);
        }
        true
    }

    /// Commands of the File page additions.
    pub(crate) fn command_prefs6(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        if cmd == "comment.insert" {
            self.prefs6.caret = !self.prefs6.caret;
            if self.prefs6.caret {
                self.tool = super::Tool::Select;
            }
            return true;
        }
        if cmd.starts_with("tool.") || cmd.starts_with("comment.") || cmd.starts_with("draw.") {
            self.prefs6.caret = false;
        }
        if let Some(rest) = cmd.strip_prefix("prefs.set.") {
            if let (Some((k, v)), Some(d)) = (rest.split_once('.'), self.prefs6.dialog.as_mut()) {
                let v: usize = v.parse().unwrap_or(0);
                match k {
                    "zoom" => d.edit.zoom = v.min(ZOOMS.len() - 1),
                    "layout" => d.edit.layout = v.min(LAYOUTS.len() - 1),
                    "units" => d.edit.units = v.min(UNITS.len() - 1),
                    "history" => d.edit.history = v.min(HISTORY.len() - 1),
                    "speechRate" => d.edit.speech_rate = v.min(RATES.len() - 1),
                    _ => {}
                }
            }
            return true;
        }
        // Round 29: pages of the File menu as commands. BlueEditor has its own.
        let page = matches!(cmd, "bs.share" | "bs.skins");
        if self.profile.is_some() && (page || matches!(cmd, "bs.batch" | "bs.revert"))
            || matches!(
                cmd,
                "bs.create" | "bs.optimizer" | "bs.actionWizard" | "bs.export" | "bs.index"
            )
        {
            self.requests.push(ReaderRequest::Command(cmd.to_owned()));
            return true;
        }
        if page {
            self.open_reader_backstage();
        }
        if page || cmd == "bs.revert" {
            self.backstage_command(cmd, m);
            return true;
        }
        match cmd {
            "bs.prefs" => {
                self.prefs6.dialog = Some(PrefsDialog {
                    edit: self.prefs6.prefs.clone(),
                    page: FIRST_PAGE,
                    rect: [0.0; 4],
                    hits: Vec::new(),
                });
                true
            }
            "bs.batch" => {
                let checks: Vec<(String, bool)> =
                    self.tabs.iter().map(|t| (t.name.clone(), true)).collect();
                let mut d = Dialog::new(
                    DialogKind::Comment,
                    self.t("pdfBatch.ask"),
                    Vec::new(),
                    vec![
                        (self.t("pdfBatch.print"), DialogButton::Ok),
                        (self.t("pdfPrint.cancel"), DialogButton::Cancel),
                    ],
                    Vec::new(),
                )
                .with_checks(checks);
                d.layout(m, self.size, self.scale);
                self.prefs6.batch_ask = Some(d);
                true
            }
            _ => false,
        }
    }

    fn pick(&mut self, what: &str, anchor: [f32; 4]) {
        let Some(d) = self.prefs6.dialog.as_ref() else {
            return;
        };
        let (list, cur): (Vec<String>, usize) = match what {
            "zoom" => (
                ZOOMS.iter().map(|z| self.zoom_label(z.0, z.1)).collect(),
                d.edit.zoom,
            ),
            "layout" => (LAYOUTS.iter().map(|z| self.t(z.0)).collect(), d.edit.layout),
            "history" => (
                HISTORY.iter().map(ToString::to_string).collect(),
                d.edit.history,
            ),
            "speechRate" => (
                RATES.iter().map(|z| self.t(z.0)).collect(),
                d.edit.speech_rate,
            ),
            _ => (UNITS.iter().map(|z| self.t(z.0)).collect(), d.edit.units),
        };
        let items = list
            .into_iter()
            .enumerate()
            .map(|(i, label)| MenuItem {
                label,
                choice: Choice::Command(format!("prefs.set.{what}.{i}")),
                checked: i == cur,
                dim: false,
            })
            .collect();
        self.menu = Some((self.reader_menu(items, anchor), "prefs"));
    }

    fn zoom_label(&self, key: &str, v: &str) -> String {
        if key.is_empty() {
            format!("{v}%")
        } else {
            self.t(key)
        }
    }

    /// Input of the Preferences and Batch Print dialogs; `Some` when used.
    pub(crate) fn route_prefs6(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if let Some(r) = self.route_caret(input, m) {
            return Some(r);
        }
        if let Some(r) = self.route_small_dialogs(input) {
            return Some(r);
        }
        // A drop-down of the dialog takes the input first.
        if self.prefs6.dialog.is_none() || self.menu.is_some() {
            return None;
        }
        match input {
            Input::Press { x, y, .. } => {
                let hit = self.prefs6.dialog.as_ref().and_then(|d| {
                    d.hits
                        .iter()
                        .find(|(r, _)| inside(*r, *x, *y))
                        .map(|h| (h.0, h.1.clone()))
                });
                let Some((r, id)) = hit else {
                    return Some(true);
                };
                if let Some(k) = id.strip_prefix("page.") {
                    if let Some(d) = self.prefs6.dialog.as_mut() {
                        d.page = k.parse().unwrap_or(0);
                    }
                } else if matches!(
                    id.as_str(),
                    "zoom" | "layout" | "units" | "history" | "speechRate"
                ) {
                    self.pick(&id, r);
                } else if CHECKS.contains(&id.as_str()) {
                    if let Some(c) = self
                        .prefs6
                        .dialog
                        .as_mut()
                        .and_then(|d| check_mut(&mut d.edit, &id))
                    {
                        *c = !*c;
                    }
                } else if id == "clearHistory" {
                    // History › Clear History: the recent list empties at once.
                    self.recent.clear();
                    self.status = self.t("pdfPrefs12.cleared");
                } else if id == "setDefault" {
                    // File Associations: Windows' Default apps page (as Help › Set to Default).
                    self.command("help.default", m);
                } else if id == "author" {
                    let cur = self
                        .prefs6
                        .dialog
                        .as_ref()
                        .map(|d| d.edit.author.clone())
                        .unwrap_or_default();
                    let mut a = Dialog::new(
                        DialogKind::Comment,
                        self.t("pdfPrefs.author"),
                        vec![(self.t("pdfPrefs.name"), cur)],
                        vec![
                            (self.t("pdfReader.ok"), DialogButton::Ok),
                            (self.t("pdfPrint.cancel"), DialogButton::Cancel),
                        ],
                        Vec::new(),
                    );
                    a.layout(m, self.size, self.scale);
                    self.prefs6.author_ask = Some(a);
                } else if id == "ok" {
                    self.prefs_ok();
                } else if id == "cancel" {
                    self.prefs6.dialog = None;
                }
                Some(true)
            }
            Input::Key(Key::Escape, _) => {
                self.prefs6.dialog = None;
                Some(true)
            }
            Input::Key(Key::Enter, _) => {
                self.prefs_ok();
                Some(true)
            }
            Input::Resize { .. } | Input::Scale(_) | Input::Tick | Input::Blink => None,
            _ => Some(true),
        }
    }

    /// Where a caret goes for a click at page point (`px`, `py`): the nearest character edge
    /// of the text there, the caret's point at the baseline (view points: left, top, right,
    /// bottom of its box).
    pub(crate) fn caret_box(&mut self, page: usize, px: f32, py: f32) -> Option<[f32; 4]> {
        let t = self.tabs.get_mut(self.active)?;
        let layer = t.view.text(page)?;
        let reach = 12.0;
        let i = layer.hit(px, py, reach)?;
        let c = layer.chars().get(i)?;
        let r = c.rect;
        let x = if px > f32::midpoint(r[0], r[2]) {
            r[2]
        } else {
            r[0]
        };
        let h = (r[3] - r[1]).max(4.0);
        let (w, ch) = (h * 0.45, h * 0.55);
        // The point at the bottom of the line's text, the base below it.
        let tip = r[3] - h * 0.18;
        Some([x - w / 2.0, tip, x + w / 2.0, tip + ch])
    }

    fn route_caret(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if let Some((d, _, _)) = self.prefs6.caret_ask.as_mut() {
            let done = match input {
                Input::Text(s) => {
                    d.text(s);
                    None
                }
                Input::Key(k, mods) => d.key(*k, *mods),
                Input::Press { x, y, .. } => d.contains(*x, *y).then(|| d.press(*x, *y)).flatten(),
                Input::Move { x, y } => {
                    d.hover(*x, *y);
                    None
                }
                Input::Resize { .. } | Input::Scale(_) | Input::Tick | Input::Blink => return None,
                _ => None,
            };
            if let Some(b) = done {
                if let Some((d, page, rect)) = self.prefs6.caret_ask.take() {
                    let text = d.values().into_iter().next().unwrap_or_default();
                    if b == DialogButton::Ok && !text.is_empty() {
                        let author = self.author.clone();
                        if let Some(t) = self.tabs.get_mut(self.active) {
                            let rect = t.view.unrotate_rect(page, rect);
                            match t
                                .view
                                .doc_mut()
                                .add_caret(page, rect, CARET, &author, &text)
                            {
                                Ok(()) => self.document_changed(),
                                Err(e) => self.status = e,
                            }
                        }
                    }
                }
            }
            return Some(true);
        }
        if !self.prefs6.caret || self.menu.is_some() || self.behind24() {
            return None;
        }
        match input {
            Input::Key(Key::Escape, _) => {
                self.prefs6.caret = false;
                Some(true)
            }
            Input::Press { x, y, .. } if inside(self.doc_rect, *x, *y) => {
                let hit = self.tabs.get(self.active)?.view.page_at(*x, *y)?;
                let (page, px, py) = hit;
                let Some(rect) = self.caret_box(page, px, py) else {
                    self.status = self.t("pdfComment.caretNoText");
                    return Some(true);
                };
                let mut d = Dialog::new(
                    DialogKind::Comment,
                    self.t("pdfComment.insertTitle"),
                    vec![(self.t("pdfComment.insertText"), String::new())],
                    vec![
                        (self.t("pdfReader.ok"), DialogButton::Ok),
                        (self.t("pdfPrint.cancel"), DialogButton::Cancel),
                    ],
                    Vec::new(),
                );
                d.layout(m, self.size, self.scale);
                self.prefs6.caret_ask = Some((d, page, rect));
                Some(true)
            }
            _ => None,
        }
    }

    fn prefs_ok(&mut self) {
        if let Some(d) = self.prefs6.dialog.take() {
            if d.edit.access.smooth_text != self.text_smooth() {
                for t in &mut self.tabs {
                    t.view.redraw_pages();
                }
            }
            self.prefs6.prefs = d.edit;
            if !self.prefs6.prefs.access.reopen {
                self.prefs6.prefs.places.clear();
            }
            self.apply_author();
            self.apply_prefs12();
            self.requests
                .push(ReaderRequest::SavePreferences(self.prefs6.prefs.to_text()));
        }
    }

    /// The author name and Batch Print lists (generic dialogs).
    fn route_small_dialogs(&mut self, input: &Input) -> Option<bool> {
        let author = self.prefs6.author_ask.is_some();
        let d = if author {
            self.prefs6.author_ask.as_mut()?
        } else {
            self.prefs6.batch_ask.as_mut()?
        };
        let done = match input {
            Input::Text(s) => {
                d.text(s);
                None
            }
            Input::Key(k, mods) => d.key(*k, *mods),
            Input::Press { x, y, .. } => d.contains(*x, *y).then(|| d.press(*x, *y)).flatten(),
            Input::Move { x, y } => {
                d.hover(*x, *y);
                None
            }
            Input::Resize { .. } | Input::Scale(_) | Input::Tick | Input::Blink => return None,
            _ => None,
        };
        if let Some(b) = done {
            let d = if author {
                self.prefs6.author_ask.take()
            } else {
                self.prefs6.batch_ask.take()
            };
            if let (Some(d), DialogButton::Ok) = (d, b) {
                let values = d.values();
                if author {
                    if let Some(p) = self.prefs6.dialog.as_mut() {
                        p.edit.author = values.into_iter().next().unwrap_or_default();
                    }
                } else {
                    self.prefs6.batch = values
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| *v == "1")
                        .map(|(i, _)| i)
                        .collect();
                    if !self.prefs6.batch.is_empty() {
                        self.requests.push(ReaderRequest::Print);
                    }
                }
            }
        }
        Some(true)
    }

    /// The Preferences dialog: categories at the left, the chosen one's rows at the right.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint_prefs6(&mut self, p: &mut dyn Painter) {
        if let Some(mut d) = self.prefs6.dialog.take() {
            self.heard31(super::access32::Own::Prefs, p, |w, p| {
                w.paint_dialog12(p, &mut d);
            });
            self.prefs6.dialog = Some(d);
            self.paint_own_keys32(p, super::access32::Own::Prefs);
            // Its drop-down lists over it (the window paints menus before dialogs).
            if let Some((menu, "prefs")) = &self.menu {
                if !self.paint_list33(p, menu) {
                    menu.paint(p, &self.theme, &self.icons);
                }
            }
        }
        for d in [&self.prefs6.batch_ask, &self.prefs6.author_ask]
            .into_iter()
            .flatten()
        {
            d.paint(p, &self.theme, self.size, true);
        }
        if let Some((d, _, _)) = &self.prefs6.caret_ask {
            d.paint(p, &self.theme, self.size, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_box_has_a_setting() {
        for id in CHECKS {
            let mut p = Prefs::default();
            let before = p.clone();
            let on = check_mut(&mut p, id).unwrap_or_else(|| panic!("{id}"));
            *on = !*on;
            assert_ne!(p, before, "{id}");
            assert_eq!(Prefs::from_text(&p.to_text()), p, "{id} is kept");
        }
    }

    #[test]
    fn preferences_round_trip_as_text() {
        let p = Prefs {
            zoom: 3,
            layout: 4,
            author: "Nguyễn Văn A".into(),
            units: 1,
            smooth: true,
            skin: 2,
            forms_highlight: false,
            fs_escape: false,
            fs_click: true,
            history: 1,
            search_whole: true,
            search_case: false,
            speech_rate: 4,
            quick: 0b10_1011,
            quick_list: "file.save,view.night".into(),
            quick_below: true,
            custom: "{\"tabs\":[],\"keys\":[]}".into(),
            skin_light: 1,
            skin_system: true,
            skin_own: [1, 2, 200],
            multi: true,
            touch: true,
            ask_rearrange: false,
            ask_veiled: false,
            find_all: true,
            access: Access20 {
                order: 2,
                over_tags: true,
                whole: false,
                large_visible: false,
                large: 7,
                layout: 1,
                zoom: 3,
                dark: true,
                pair: 2,
                tint: 3,
                required: 4,
                reopen: false,
                smooth_text: false,
                caret: true,
                ask_untagged: true,
            },
            places: vec![("D:/a=b|c.pdf".into(), 7)],
            stamps24: vec![("Đã trả".into(), [1, 2, 0xf3], true, false)],
            fav_stamps24: Vec::new(),
        };
        let t = p.to_text();
        assert!(t.contains("zoom=width") && t.contains("units=mm"));
        assert!(t.contains("history=10") && t.contains("speechRate=6"));
        assert_eq!(Prefs::from_text(&t), p);
        assert_eq!(Prefs::from_text("zoom=nonsense\nfoo=1"), Prefs::default());
        // Files written before round 12 keep the reference's defaults for the new keys.
        let old = Prefs::from_text("zoom=page\nsmooth=1\n");
        assert!(old.forms_highlight && old.fs_escape && old.fs_click);
        assert_eq!(HISTORY[old.history], 20);
    }

    #[test]
    fn round12_preferences_change_the_window() {
        let doc = bo_pdfread::PdfDocument::open(
            crate::reader_tests::pdf(1),
            bo_pdfread::standard_fonts(),
        )
        .expect("pdf");
        let mut w = ReaderWindow::new("en-US");
        w.open(doc, "t.pdf", None);
        w.set_recent((0..30).map(|i| format!("C:/d/{i}.pdf").into()).collect());
        w.set_preferences(
            "formsHighlight=0\nsearchWhole=1\nsearchCase=1\nspeechRate=-6\nhistory=5\nfsEscape=0\n",
        );
        assert!(!w.tabs4.highlight_fields);
        assert_eq!(w.find_options8(), (true, true));
        assert_eq!(w.view4.rate, -6);
        assert_eq!(w.recent().len(), 5);
        assert_eq!(w.full_screen_prefs6(), (false, true));
        // The dialog: the reference's 26 categories, opening on General; a check box row toggles.
        w.run_command("bs.prefs", &crate::reader_tests::Fixed);
        let mut p = crate::reader_tests::Rec::default();
        w.paint_prefs6(&mut p);
        let d = w.prefs6.dialog.as_ref().expect("dialog");
        assert_eq!(d.page, FIRST_PAGE);
        assert_eq!(
            d.hits.iter().filter(|h| h.1.starts_with("page.")).count(),
            prefs12::CATS.len()
        );
        // Full Screen page: Escape exits is off (set above); a click turns it on, OK keeps it.
        let page = d.hits.iter().find(|h| h.1 == "page.6").map(|h| h.0);
        let r = page.expect("full screen page");
        let click = |w: &mut ReaderWindow, r: [f32; 4]| {
            let (x, y) = (r[0] + 4.0, r[1] + r[3] / 2.0);
            w.handle(
                Input::Press {
                    x,
                    y,
                    count: 1,
                    shift: false,
                },
                &crate::reader_tests::Fixed,
            );
            w.handle(Input::Release { x, y }, &crate::reader_tests::Fixed);
        };
        click(&mut w, r);
        w.paint_prefs6(&mut p);
        let row = w
            .prefs6
            .dialog
            .as_ref()
            .and_then(|d| d.hits.iter().find(|h| h.1 == "fsEscape").map(|h| h.0));
        click(&mut w, row.expect("escape row"));
        w.handle(
            Input::Key(Key::Enter, crate::Mods::default()),
            &crate::reader_tests::Fixed,
        );
        assert_eq!(w.full_screen_prefs6(), (true, true));
        assert!(w
            .take_requests()
            .iter()
            .any(|r| matches!(r, ReaderRequest::SavePreferences(t) if t.contains("fsEscape=1"))));
    }

    #[test]
    fn saved_measurements_use_the_preferred_unit() {
        let doc = bo_pdfread::PdfDocument::open(
            crate::reader_tests::pdf(1),
            bo_pdfread::standard_fonts(),
        )
        .expect("pdf");
        let mut w = ReaderWindow::new("en-US");
        w.open(doc, "t.pdf", None);
        // Centimetres: 144 pt = 5.08 cm, in the label, the contents and the /Measure.
        w.prefs6.prefs.units = 2;
        let shape = bo_pdfread::Shape::Distance([60.0, 100.0], [204.0, 100.0]);
        assert_eq!(w.unit_label(&shape).as_deref(), Some("5.08 cm"));
        w.add_shape(0, &shape, "");
        let doc = w.view().expect("view").doc();
        let a = doc.annotations().pop().expect("annot");
        assert_eq!(a.contents, "5.08 cm");
        assert_eq!(doc.measure_unit(&a).label, "cm");
    }
}
