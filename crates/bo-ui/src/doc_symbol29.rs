//! Insert › Symbol › More Symbols… of BlueDoc round 29 (docs/ui/REPORT.md "Vòng 29"): the
//! reference word processor's Symbol dialog, measured at 125 % (665 × 513 px without the
//! invisible frame): two tabs — *Symbols* (Font and Subset boxes, a 16 × 4 grid of 37 × 40 px
//! cells with a scroll bar, Recently used symbols, the Unicode name, Character code and
//! "from" (Unicode hex, ASCII decimal / hex; Symbol decimal / hex for a symbol font),
//! AutoCorrect…, Shortcut Key… and the shortcut of the chosen character) and *Special
//! Characters* (character, name and shortcut key). Insert puts the character at the caret and
//! keeps the dialog open (Cancel becomes Close), a double click inserts; recently used
//! symbols are shared with the ribbon's Symbol gallery. Character names come from the Unicode
//! Character Database (`doc_symnames29.rs`). A child module of `doc_forms`.
use super::{DocForm, DocFormKind, FormContext, FormOut, Kind};
use crate::strings::Strings;
use crate::{Font, Input, Key, Painter, TextMeasure};
use bo_render::Rgba;
use serde_json::json;

#[path = "doc_symnames29.rs"]
mod names;

fn t(s: &Strings, key: &str, fallback: &str) -> String {
    let v = s.get(key);
    if v == key {
        fallback.to_owned()
    } else {
        v.to_owned()
    }
}

/// Fonts whose characters are symbol-encoded (U+F020–U+F0FF, codes 32–255).
const SYMBOL_FONTS: [&str; 9] = [
    "Symbol",
    "Wingdings",
    "Wingdings 2",
    "Wingdings 3",
    "Webdings",
    "Marlett",
    "MT Extra",
    "Bookshelf Symbol 7",
    "MS Reference Specialty",
];

/// Is `family` a symbol font?
pub(crate) fn is_symbol_font(family: &str) -> bool {
    SYMBOL_FONTS.iter().any(|f| f.eq_ignore_ascii_case(family))
}

/// Grid: columns, rows shown, cell pitch (reference pixels, lines included).
pub(super) const COLS: usize = 16;
pub(super) const ROWS: usize = 4;
const PITCH_X: f32 = 37.0;
const PITCH_Y: f32 = 40.0;
/// Width of the grid's scroll bar and where it starts (reference pixels in the canvas).
const BAR_X: f32 = 594.0;
const BAR_W: f32 = 20.0;
/// Special Characters list: row height, first row, scroll bar start.
const SPEC_ROW: f32 = 17.0;
const SPEC_TOP: f32 = 2.0;
const SPEC_BAR_X: f32 = 596.0;
/// Rows of the Special Characters list that fit.
const SPEC_ROWS: usize = 16;

const FRAME: Rgba = Rgba(0x82, 0x87, 0x90, 255);
const LINE: Rgba = Rgba(0, 0, 0, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const SEL: Rgba = Rgba(0x00, 0x78, 0xd4, 255);
const INK: Rgba = Rgba(0, 0, 0, 255);
const TRACK: Rgba = Rgba(0xf0, 0xf0, 0xf0, 255);
const THUMB: Rgba = Rgba(0x85, 0x85, 0x85, 255);

/// Special Characters: character, name key, English name, shortcut shown (the reference's
/// list and its key column on this machine).
const SPECIALS: [(char, &str, &str, &str); 20] = [
    ('\u{2014}', "doc29.emDash", "Em Dash", "Alt+Ctrl+Num -"),
    ('\u{2013}', "doc29.enDash", "En Dash", "Ctrl+Num -"),
    (
        '\u{2011}',
        "doc29.nbHyphen",
        "Nonbreaking Hyphen",
        "Alt+Shift+_",
    ),
    ('\u{ad}', "doc29.optHyphen", "Optional Hyphen", "Alt+Ctrl+-"),
    ('\u{2003}', "doc29.emSpace", "Em Space", ""),
    ('\u{2002}', "doc29.enSpace", "En Space", ""),
    ('\u{2005}', "doc29.qmSpace", "1/4 Em Space", ""),
    (
        '\u{a0}',
        "doc29.nbSpace",
        "Nonbreaking Space",
        "Ctrl+Shift+Space",
    ),
    ('\u{a9}', "doc29.copyright", "Copyright", ""),
    ('\u{ae}', "doc29.registered", "Registered", "Alt+Ctrl+R"),
    ('\u{2122}', "doc29.trademark", "Trademark", "Alt+Ctrl+T"),
    ('\u{a7}', "doc29.section", "Section", ""),
    ('\u{b6}', "doc29.paragraph", "Paragraph", ""),
    ('\u{2026}', "doc29.ellipsis", "Ellipsis", "Alt+Ctrl+."),
    (
        '\u{2018}',
        "doc29.lsquo",
        "Single Opening Quote",
        "Ctrl+`,`",
    ),
    (
        '\u{2019}',
        "doc29.rsquo",
        "Single Closing Quote",
        "Ctrl+','",
    ),
    (
        '\u{201c}',
        "doc29.ldquo",
        "Double Opening Quote",
        "Ctrl+`,\"",
    ),
    (
        '\u{201d}',
        "doc29.rdquo",
        "Double Closing Quote",
        "Ctrl+',\"",
    ),
    ('\u{200c}', "doc29.zwnj", "No-Width Optional Break", ""),
    ('\u{200d}', "doc29.zwj", "No-Width Non Break", ""),
];

/// Glyphs drawn for the special characters that have no visible shape.
fn special_glyph(c: char) -> String {
    match c {
        '\u{a0}' => "°".into(),
        '\u{ad}' => "¬".into(),
        '\u{2011}' => "-".into(),
        '\u{2002}' | '\u{2003}' | '\u{2005}' | '\u{200c}' | '\u{200d}' => String::new(),
        c => c.to_string(),
    }
}

/// Windows-1252 characters of bytes 0x80–0x9F (ASCII mode of "(normal text)").
const CP1252_HIGH: [u32; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// The byte of `c` in Windows-1252, when it has one.
fn cp1252_byte(c: char) -> Option<u32> {
    let u = c as u32;
    if (0x20..0x7F).contains(&u) || (0xA0..=0xFF).contains(&u) {
        return Some(u);
    }
    CP1252_HIGH
        .iter()
        .position(|x| *x == u && u != 0)
        .and_then(|i| u32::try_from(i).ok())
        .map(|i| 0x80 + i)
}

/// Unicode name of `c` in the dialog's title case ("Euro Sign").
pub(super) fn unicode_name(c: char) -> String {
    let hex = format!("{:04X} ", c as u32);
    let Some(line) = names::NAMES.lines().find(|l| l.starts_with(&hex)) else {
        return String::new();
    };
    line[hex.len()..]
        .split(' ')
        .map(|w| {
            let mut out = String::new();
            for (i, ch) in w.chars().enumerate() {
                if i == 0 {
                    out.push(ch);
                } else {
                    out.extend(ch.to_lowercase());
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// How the character code is read and shown ("from").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    UnicodeHex,
    AsciiDec,
    AsciiHex,
    SymbolDec,
    SymbolHex,
}

/// State of the open Symbol dialog.
#[derive(Default)]
pub(crate) struct Sym29 {
    /// Characters of the grid.
    chars: Vec<char>,
    /// (subset index into `names::SUBSETS`, first grid index) of the subsets present.
    subsets: Vec<(usize, usize)>,
    /// First row shown, chosen cell.
    top: usize,
    sel: usize,
    /// Recently used symbols with their font ("" = normal text), most recent first.
    pub(crate) recent: Vec<(char, String)>,
    /// Special Characters: chosen row, first row shown.
    spec_sel: usize,
    spec_top: usize,
    /// Measured glyph boxes: font, character, width, height (device pixels).
    widths: Vec<(String, char, f32, f32)>,
    /// The keyboard is on the grid (after a click in it).
    grid_focus: bool,
    /// Something was inserted (Cancel reads Close).
    pub(crate) inserted: bool,
    /// Close label.
    close: String,
    /// Shortcut key label.
    shortcut: String,
}

/// Which dialogs this module builds.
pub(super) fn handles(kind: DocFormKind) -> bool {
    kind == DocFormKind::Symbol29
}

/// Build the dialog. `c.extra["r29"]["recent"]` holds the recent symbols as
/// `[{"c": "€", "font": ""}]`; `c.fonts` the font families; `c.font` the caret's font.
pub(super) fn open(kind: DocFormKind, s: &Strings, c: &FormContext) -> DocForm {
    let tr = |k: &str, f: &str| t(s, k, f);
    let tabs = vec![
        tr("doc29.symbols", "Symbols"),
        tr("doc29.special", "Special Characters"),
    ];
    let mut f = DocForm::new(kind, &tr("doc29.symTitle", "Symbol"), (665.0, 513.0), tabs);
    let p0 = Some(0);
    let p1 = Some(1);
    let label = |f: &mut DocForm, id: &'static str, page, r: [f32; 4], text: String| {
        f.form.add(id, page, r, Kind::Label(text));
    };
    label(
        &mut f,
        "fontL",
        p0,
        [25.0, 91.0, 34.0, 18.0],
        tr("doc29.font", "Font:"),
    );
    let mut fonts: Vec<String> = c.fonts.clone();
    fonts.sort_by_key(|a| a.to_lowercase());
    fonts.dedup();
    let mut items = vec![tr("doc29.normalText", "(normal text)")];
    items.extend(fonts);
    f.form.add(
        "font",
        p0,
        [57.0, 88.0, 242.0, 26.0],
        Kind::Combo { items, sel: 0 },
    );
    label(
        &mut f,
        "subsetL",
        p0,
        [322.0, 91.0, 56.0, 18.0],
        tr("doc29.subset", "Subset:"),
    );
    f.form.add(
        "subset",
        p0,
        [382.0, 88.0, 256.0, 26.0],
        Kind::Combo {
            items: Vec::new(),
            sel: 0,
        },
    );
    f.form
        .add("symGrid", p0, [24.0, 119.0, 615.0, 164.0], Kind::Canvas);
    label(
        &mut f,
        "recentL",
        p0,
        [25.0, 295.0, 260.0, 18.0],
        tr("doc29.recent", "Recently used symbols:"),
    );
    f.form
        .add("symRecent", p0, [24.0, 316.0, 596.0, 44.0], Kind::Canvas);
    label(
        &mut f,
        "nameL",
        p0,
        [25.0, 371.0, 250.0, 18.0],
        tr("doc29.unicodeName", "Unicode name:"),
    );
    label(
        &mut f,
        "symName",
        p0,
        [25.0, 396.0, 260.0, 18.0],
        String::new(),
    );
    label(
        &mut f,
        "codeL",
        p0,
        [287.0, 385.0, 96.0, 18.0],
        tr("doc29.charCode", "Character code:"),
    );
    f.form.add(
        "code",
        p0,
        [384.0, 380.0, 63.0, 26.0],
        Kind::Edit {
            value: Vec::new(),
            caret: 0,
        },
    );
    label(
        &mut f,
        "fromL",
        p0,
        [461.0, 385.0, 36.0, 18.0],
        tr("doc29.from", "from:"),
    );
    f.form.add(
        "from",
        p0,
        [498.0, 379.0, 143.0, 27.0],
        Kind::Combo {
            items: Vec::new(),
            sel: 0,
        },
    );
    label(
        &mut f,
        "shortcutL",
        p0,
        [278.0, 428.0, 360.0, 18.0],
        String::new(),
    );
    label(
        &mut f,
        "charL",
        p1,
        [25.0, 88.0, 100.0, 18.0],
        tr("doc29.character", "Character:"),
    );
    label(
        &mut f,
        "keyL",
        p1,
        [323.0, 88.0, 120.0, 18.0],
        tr("doc29.shortcutKeyCol", "Shortcut key:"),
    );
    f.form
        .add("symSpecial", p1, [24.0, 108.0, 617.0, 293.0], Kind::Canvas);
    f.button(
        "autocorrect",
        [25.0, 422.0, 111.0, 28.0],
        &tr("doc29.autoCorrect", "AutoCorrect..."),
        false,
    );
    f.button(
        "shortcut",
        [151.0, 422.0, 112.0, 28.0],
        &tr("doc29.shortcutKey", "Shortcut Key..."),
        false,
    );
    f.button(
        "insert",
        [415.0, 473.0, 113.0, 30.0],
        &tr("doc29.insert", "Insert"),
        true,
    );
    f.button(
        "cancel",
        [542.0, 473.0, 113.0, 30.0],
        &tr("common.cancel", "Cancel"),
        false,
    );
    // Access keys of the reference (underlined letters read from its dialog).
    for (id, at) in [
        ("fontL", 0),
        ("subsetL", 1),
        ("recentL", 0),
        ("codeL", 1),
        ("fromL", 2),
        ("autocorrect", 0),
        ("shortcut", 9),
        ("insert", 0),
        ("charL", 0),
        ("keyL", 0),
    ] {
        f.form.set_access(id, at);
    }
    let recent: Vec<(char, String)> = c.extra["r29"]["recent"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    Some((
                        v["c"].as_str()?.chars().next()?,
                        v["font"].as_str().unwrap_or("").to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    f.r29 = Some(Box::new(Sym29 {
        recent,
        close: tr("docR3.close", "Close"),
        shortcut: tr("doc29.shortcutKeyCol", "Shortcut key:"),
        ..Sym29::default()
    }));
    f.preview = special_names(s);
    f.r29_fill_from(None);
    f.r29_rebuild();
    // The keyboard starts on the grid, as the reference.
    if let Some(st) = f.r29.as_mut() {
        st.grid_focus = true;
    }
    f
}

impl DocForm {
    fn r29_state(&self) -> Option<&Sym29> {
        self.r29.as_deref()
    }

    /// The font chosen ("" = normal text).
    fn r29_font(&self) -> String {
        match self.sel("font") {
            Some(0) | None => String::new(),
            Some(_) => self.text("font"),
        }
    }

    fn r29_code(&self) -> Code {
        let symbol = is_symbol_font(&self.r29_font());
        match (symbol, self.sel("from").unwrap_or(0)) {
            (true, 1) => Code::SymbolHex,
            (true, _) => Code::SymbolDec,
            (false, 1) => Code::AsciiDec,
            (false, 2) => Code::AsciiHex,
            _ => Code::UnicodeHex,
        }
    }

    /// The "from" items for the font (`keep`: the choice to keep when it still applies).
    fn r29_fill_from(&mut self, keep: Option<usize>) {
        let symbol = is_symbol_font(&self.r29_font());
        let items: Vec<String> = if symbol {
            vec!["Symbol (decimal)".into(), "Symbol (hex)".into()]
        } else {
            vec![
                "Unicode (hex)".into(),
                "ASCII (decimal)".into(),
                "ASCII (hex)".into(),
            ]
        };
        let n = items.len();
        self.form
            .set_items("from", items, Some(keep.filter(|k| *k < n).unwrap_or(0)));
    }

    /// Characters of the grid for the font and code, the subsets and the selection.
    fn r29_rebuild(&mut self) {
        let code = self.r29_code();
        let mut chars: Vec<char> = Vec::new();
        let mut subsets: Vec<(usize, usize)> = Vec::new();
        match code {
            Code::SymbolDec | Code::SymbolHex => {
                chars.extend((0xF020..=0xF0FF).filter_map(char::from_u32));
            }
            Code::AsciiDec | Code::AsciiHex => {
                chars.extend((0x20..0x7F).filter_map(char::from_u32));
                chars.extend(
                    CP1252_HIGH
                        .iter()
                        .filter(|u| **u != 0)
                        .filter_map(|u| char::from_u32(*u)),
                );
                chars.extend((0xA0..=0xFF).filter_map(char::from_u32));
            }
            Code::UnicodeHex => {
                let mut sub = usize::MAX;
                for line in names::NAMES.lines() {
                    let Some(c) = line
                        .get(..4)
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32)
                    else {
                        continue;
                    };
                    let u = c as u32;
                    if let Some(k) = names::SUBSETS
                        .iter()
                        .position(|(_, a, b)| (*a..=*b).contains(&u))
                    {
                        if k != sub {
                            sub = k;
                            subsets.push((k, chars.len()));
                        }
                    }
                    chars.push(c);
                }
            }
        }
        let unicode = code == Code::UnicodeHex;
        let items: Vec<String> = subsets
            .iter()
            .map(|(k, _)| names::SUBSETS[*k].0.to_owned())
            .collect();
        self.form.set_items("subset", items, Some(0));
        self.form.show("subset", unicode);
        self.form.show("subsetL", unicode);
        if let Some(st) = self.r29.as_mut() {
            st.chars = chars;
            st.subsets = subsets;
            st.sel = 0;
            st.top = 0;
        }
        self.r29_show_sel();
    }

    /// Show the chosen character: name, code, subset, shortcut; keep it in view.
    fn r29_show_sel(&mut self) {
        let code = self.r29_code();
        let font = self.r29_font();
        let Some(st) = self.r29.as_mut() else {
            return;
        };
        let Some(&c) = st.chars.get(st.sel) else {
            return;
        };
        let row = st.sel / COLS;
        if row < st.top {
            st.top = row;
        } else if row >= st.top + ROWS {
            st.top = row + 1 - ROWS;
        }
        let u = c as u32;
        let byte = cp1252_byte(c).unwrap_or(u);
        let sym = u.saturating_sub(0xF000);
        let (shown, name) = match code {
            Code::UnicodeHex => (format!("{u:04X}"), unicode_name(c)),
            Code::AsciiDec => (format!("{byte:03}"), unicode_name(c)),
            Code::AsciiHex => (format!("{byte:02X}"), unicode_name(c)),
            Code::SymbolDec => (format!("{sym}"), format!("{font}: {sym}")),
            Code::SymbolHex => (format!("{sym:02X}"), format!("{font}: {sym}")),
        };
        let shortcut = if code == Code::UnicodeHex {
            format!("{} {u:04X}, Alt+X", st.shortcut)
        } else {
            st.shortcut.clone()
        };
        let subset = st.subsets.iter().rposition(|(_, first)| *first <= st.sel);
        self.set_label("symName", &name);
        self.set_label("shortcutL", &shortcut);
        self.form.set_text("code", &shown);
        if let Some(k) = subset {
            self.form.set_sel("subset", Some(k));
        }
    }

    /// Measure the glyphs about to be drawn (grid rows shown and the recent row) so they are
    /// centred in their cells.
    pub(crate) fn r29_measure(&mut self, m: &dyn TextMeasure) {
        let font = self.r29_font();
        let size = self.form.font().size * 1.75;
        let Some(st) = self.r29.as_mut() else {
            return;
        };
        let first = st.top * COLS;
        let mut want: Vec<(String, char)> = st
            .chars
            .iter()
            .skip(first)
            .take(COLS * ROWS)
            .map(|c| (font.clone(), *c))
            .collect();
        want.extend(st.recent.iter().take(COLS).cloned().map(|(c, f)| (f, c)));
        for (f, c) in want {
            if st.widths.iter().any(|(wf, wc, ..)| *wf == f && *wc == c) {
                continue;
            }
            let fam = if f.is_empty() { "Segoe UI" } else { f.as_str() };
            let (w, h) = m.measure_font(
                &c.to_string(),
                &Font {
                    family: fam,
                    size,
                    weight: 400,
                    italic: false,
                    underline: false,
                },
            );
            st.widths.push((f, c, w, h));
        }
    }

    /// Insert the chosen character (Symbols tab) or special character.
    fn r29_insert(&mut self) -> FormOut {
        let font = self.r29_font();
        let tab = self.form.tab;
        let Some(st) = self.r29.as_mut() else {
            return FormOut::Redraw;
        };
        let (c, font) = if tab == 1 {
            match SPECIALS.get(st.spec_sel) {
                Some(s) => (s.0, String::new()),
                None => return FormOut::Redraw,
            }
        } else {
            match st.chars.get(st.sel) {
                Some(c) => (*c, font),
                None => return FormOut::Redraw,
            }
        };
        let mut cmds = vec![json!({ "cmd": "insertText", "text": c.to_string() })];
        if !font.is_empty() {
            // The inserted character takes the dialog's font (§17.3.2.26 rFonts).
            cmds.push(json!({ "cmd": "move", "motion": "left", "extend": true }));
            cmds.push(json!({ "cmd": "formatText", "format": { "kind": "font", "name": font } }));
            cmds.push(json!({ "cmd": "move", "motion": "right" }));
        }
        if tab == 0 {
            st.recent.retain(|(rc, rf)| !(*rc == c && *rf == font));
            st.recent.insert(0, (c, font.clone()));
            st.recent.truncate(20);
            cmds.push(json!({
                "cmd": "ui.action",
                "id": format!("r29.recent:{:X}:{font}", c as u32),
            }));
        }
        st.inserted = true;
        let close = st.close.clone();
        if let Some(Kind::Button { label, .. }) = self.form.get_mut("cancel").map(|c| &mut c.kind) {
            *label = close;
        }
        FormOut::Run(cmds, false)
    }

    /// Mouse, wheel and keys of the grid, the recent row and the Special Characters list;
    /// `None` lets the form have the input.
    pub(super) fn r29_input(&mut self, input: &Input) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        let tab = self.form.tab;
        let rect = |f: &Self, id: &str| f.form.get(id).map(|c| c.rect);
        let inside = |r: [f32; 4], x: f32, y: f32| {
            x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
        };
        match *input {
            Input::Press { x, y, count, .. } => {
                let (lx, ly) = self.form.to_local(x, y);
                if tab == 0 {
                    if let Some(r) = rect(self, "symGrid").filter(|r| inside(*r, lx, ly)) {
                        return Some(self.r29_grid_press(lx - r[0], ly - r[1], count));
                    }
                    if let Some(r) = rect(self, "symRecent").filter(|r| inside(*r, lx, ly)) {
                        return Some(self.r29_recent_press(lx - r[0], count));
                    }
                } else if let Some(r) = rect(self, "symSpecial").filter(|r| inside(*r, lx, ly)) {
                    return Some(self.r29_special_press(lx - r[0], ly - r[1], count));
                }
                if let Some(st) = self.r29.as_mut() {
                    st.grid_focus = false;
                }
                None
            }
            Input::Wheel(d) => {
                let (lx, ly) = self.form.to_local(self.pointer.0, self.pointer.1);
                let step: i64 = if d > 0.0 { -1 } else { 1 };
                if tab == 0 && rect(self, "symGrid").is_some_and(|r| inside(r, lx, ly)) {
                    let st = self.r29.as_mut()?;
                    let max = st.chars.len().div_ceil(COLS).saturating_sub(ROWS);
                    st.top = (st.top as i64 + step).clamp(0, max as i64) as usize;
                    return Some(FormOut::Redraw);
                }
                if tab == 1 && rect(self, "symSpecial").is_some_and(|r| inside(r, lx, ly)) {
                    let st = self.r29.as_mut()?;
                    let max = SPECIALS.len().saturating_sub(SPEC_ROWS);
                    st.spec_top = (st.spec_top as i64 + 3 * step).clamp(0, max as i64) as usize;
                    return Some(FormOut::Redraw);
                }
                None
            }
            Input::Key(key, m) if !m.ctrl && !m.alt => {
                let on_grid = tab == 0 && self.r29_state().is_some_and(|s| s.grid_focus);
                if on_grid {
                    let st = self.r29.as_mut()?;
                    let n = st.chars.len();
                    let at = st.sel;
                    let to = match key {
                        Key::Left => at.saturating_sub(1),
                        Key::Right => (at + 1).min(n.saturating_sub(1)),
                        Key::Up => at.saturating_sub(COLS),
                        Key::Down => (at + COLS).min(n.saturating_sub(1)),
                        Key::PageUp => at.saturating_sub(COLS * ROWS),
                        Key::PageDown => (at + COLS * ROWS).min(n.saturating_sub(1)),
                        Key::Home => at - at % COLS,
                        Key::End => (at - at % COLS + COLS - 1).min(n.saturating_sub(1)),
                        Key::Enter => return Some(self.r29_insert()),
                        Key::Tab => {
                            st.grid_focus = false;
                            return None;
                        }
                        _ => return None,
                    };
                    st.sel = to;
                    self.r29_show_sel();
                    return Some(FormOut::Redraw);
                }
                if tab == 1 {
                    let st = self.r29.as_mut()?;
                    let n = SPECIALS.len();
                    let to = match key {
                        Key::Up => st.spec_sel.saturating_sub(1),
                        Key::Down => (st.spec_sel + 1).min(n - 1),
                        Key::Home => 0,
                        Key::End => n - 1,
                        Key::Enter => return Some(self.r29_insert()),
                        _ => return None,
                    };
                    st.spec_sel = to;
                    if to < st.spec_top {
                        st.spec_top = to;
                    } else if to >= st.spec_top + SPEC_ROWS {
                        st.spec_top = to + 1 - SPEC_ROWS;
                    }
                    return Some(FormOut::Redraw);
                }
                None
            }
            _ => None,
        }
    }

    fn r29_grid_press(&mut self, x: f32, y: f32, count: u8) -> FormOut {
        let Some(st) = self.r29.as_mut() else {
            return FormOut::Redraw;
        };
        st.grid_focus = true;
        let total_rows = st.chars.len().div_ceil(COLS);
        let max = total_rows.saturating_sub(ROWS);
        if x >= BAR_X {
            // Scroll bar: arrows at the ends, the track pages.
            let h = 164.0;
            st.top = if y < BAR_W {
                st.top.saturating_sub(1)
            } else if y > h - BAR_W {
                (st.top + 1).min(max)
            } else {
                let (ty, th) = bar_thumb(h, st.top, total_rows, ROWS);
                if y < ty {
                    st.top.saturating_sub(ROWS)
                } else if y > ty + th {
                    (st.top + ROWS).min(max)
                } else {
                    st.top
                }
            };
            return FormOut::Redraw;
        }
        let col = ((x - 1.0) / PITCH_X).floor().clamp(0.0, (COLS - 1) as f32) as usize;
        let row = ((y - 1.0) / PITCH_Y).floor().clamp(0.0, (ROWS - 1) as f32) as usize;
        let at = (st.top + row) * COLS + col;
        if at < st.chars.len() {
            st.sel = at;
            self.r29_show_sel();
            if count >= 2 {
                return self.r29_insert();
            }
        }
        FormOut::Redraw
    }

    fn r29_recent_press(&mut self, x: f32, count: u8) -> FormOut {
        let at = ((x - 1.0) / PITCH_X).floor().max(0.0) as usize;
        let Some((c, font)) = self.r29_state().and_then(|s| s.recent.get(at).cloned()) else {
            return FormOut::Redraw;
        };
        // Choose the symbol's font, then the symbol in the grid.
        let want = if font.is_empty() {
            Some(0)
        } else {
            match self.form.get("font").map(|c| &c.kind) {
                Some(Kind::Combo { items, .. }) => items.iter().position(|i| *i == font),
                _ => None,
            }
        };
        if let Some(k) = want {
            if self.sel("font") != Some(k) {
                self.form.set_sel("font", Some(k));
                self.r29_fill_from(None);
                self.r29_rebuild();
            }
        }
        if let Some(st) = self.r29.as_mut() {
            if let Some(i) = st.chars.iter().position(|x| *x == c) {
                st.sel = i;
            }
            st.grid_focus = true;
        }
        self.r29_show_sel();
        if count >= 2 {
            return self.r29_insert();
        }
        FormOut::Redraw
    }

    fn r29_special_press(&mut self, x: f32, y: f32, count: u8) -> FormOut {
        let Some(st) = self.r29.as_mut() else {
            return FormOut::Redraw;
        };
        if x >= SPEC_BAR_X {
            let max = SPECIALS.len().saturating_sub(SPEC_ROWS);
            st.spec_top = if y < 146.0 {
                st.spec_top.saturating_sub(SPEC_ROWS)
            } else {
                (st.spec_top + SPEC_ROWS).min(max)
            };
            return FormOut::Redraw;
        }
        let at = st.spec_top + ((y - SPEC_TOP) / SPEC_ROW).floor().max(0.0) as usize;
        if at < SPECIALS.len() {
            st.spec_sel = at;
            if count >= 2 {
                return self.r29_insert();
            }
        }
        FormOut::Redraw
    }

    /// A control changed.
    pub(super) fn r29_changed(&mut self, id: &str) {
        match id {
            "font" => {
                self.r29_fill_from(None);
                self.r29_rebuild();
            }
            "from" => {
                let keep = self.sel("from");
                let c = self.r29_state().and_then(|s| s.chars.get(s.sel).copied());
                self.r29_fill_from(keep);
                self.r29_rebuild();
                if let (Some(c), Some(st)) = (c, self.r29.as_mut()) {
                    if let Some(i) = st.chars.iter().position(|x| *x == c) {
                        st.sel = i;
                    }
                }
                self.r29_show_sel();
            }
            "subset" => {
                let k = self.sel("subset").unwrap_or(0);
                if let Some(st) = self.r29.as_mut() {
                    if let Some((_, first)) = st.subsets.get(k) {
                        st.sel = *first;
                        st.top = first / COLS;
                    }
                }
                self.r29_show_sel();
            }
            "code" => {
                let typed = self.text("code");
                let code = self.r29_code();
                let v = match code {
                    Code::UnicodeHex | Code::AsciiHex | Code::SymbolHex => {
                        u32::from_str_radix(typed.trim(), 16).ok()
                    }
                    Code::AsciiDec | Code::SymbolDec => typed.trim().parse::<u32>().ok(),
                };
                let target = v.and_then(|v| match code {
                    Code::UnicodeHex => char::from_u32(v),
                    Code::SymbolDec | Code::SymbolHex => char::from_u32(0xF000 + v),
                    Code::AsciiDec | Code::AsciiHex => match v {
                        0x80..=0x9F => char::from_u32(CP1252_HIGH[(v - 0x80) as usize]),
                        _ => char::from_u32(v),
                    },
                });
                if let (Some(c), Some(st)) = (target, self.r29.as_mut()) {
                    if let Some(i) = st.chars.iter().position(|x| *x == c) {
                        st.sel = i;
                        let row = i / COLS;
                        if row < st.top || row >= st.top + ROWS {
                            st.top = row;
                        }
                        // Keep the typed text: only the name and the subset follow.
                        let name = unicode_name(c);
                        self.set_label("symName", &name);
                    }
                }
            }
            _ => {}
        }
    }

    /// Buttons of the Symbol dialog.
    pub(super) fn r29_clicked(&mut self, id: &str) -> Option<FormOut> {
        if !handles(self.kind) {
            return None;
        }
        Some(match id {
            "insert" => self.r29_insert(),
            // AutoCorrect… with the chosen character in "With" (over this dialog).
            "autocorrect" => {
                let st = self.r29_state()?;
                let c = if self.form.tab == 1 {
                    SPECIALS.get(st.spec_sel).map(|s| s.0)
                } else {
                    st.chars.get(st.sel).copied()
                };
                match c {
                    Some(c) => FormOut::Run(
                        vec![json!({
                            "cmd": "ui.action",
                            "id": format!("r29.autocorrect:{:X}", c as u32),
                        })],
                        false,
                    ),
                    None => FormOut::Redraw,
                }
            }
            "shortcut" => FormOut::Stash(DocFormKind::CustomizeKeyboard),
            _ => FormOut::Redraw,
        })
    }

    /// Enter / OK: insert.
    pub(super) fn r29_ok(&mut self) -> Option<FormOut> {
        handles(self.kind).then(|| self.r29_insert())
    }

    /// The chosen character and the grid's first row (tests).
    #[cfg(test)]
    pub(crate) fn r29_sel_for_test(&self) -> Option<(char, usize)> {
        let st = self.r29_state()?;
        Some((*st.chars.get(st.sel)?, st.top))
    }

    /// Recent symbols of the dialog (tests).
    #[cfg(test)]
    pub(crate) fn r29_recent_for_test(&self) -> Vec<char> {
        self.r29_state()
            .map(|s| s.recent.iter().map(|r| r.0).collect())
            .unwrap_or_default()
    }

    /// Send an input to the dialog (tests).
    #[cfg(test)]
    pub(crate) fn r29_changed_for_test(&mut self, id: &str) {
        self.r29_changed(id);
    }
}

/// Top and height of the scroll thumb in a bar of height `h` (arrows `BAR_W` high at both
/// ends).
fn bar_thumb(h: f32, top: usize, total: usize, shown: usize) -> (f32, f32) {
    let track = h - 2.0 * BAR_W;
    if total <= shown {
        return (BAR_W, track);
    }
    let th = (track * shown as f32 / total as f32).max(12.0);
    let ty = BAR_W + (track - th) * top as f32 / (total - shown) as f32;
    (ty, th)
}

/// A thin scroll bar (Windows 11 style, as the reference's): track, small arrows, thumb.
fn paint_bar(p: &mut dyn Painter, r: [f32; 4], k: f32, top: usize, total: usize, shown: usize) {
    p.fill_rect(r[0], r[1], r[2], r[3], TRACK);
    let (ty, th) = bar_thumb(r[3] / k, top, total, shown);
    let cx = r[0] + r[2] / 2.0;
    p.fill_rect(
        (cx - 1.5 * k).round(),
        r[1] + ty * k,
        (3.0 * k).round(),
        th * k,
        THUMB,
    );
    // Small arrows.
    for (up, y) in [(true, r[1] + 7.0 * k), (false, r[1] + r[3] - 7.0 * k)] {
        for i in 0..3 {
            let w = (1.0 + 2.0 * i as f32) * k * 0.7;
            let dy = if up { i as f32 } else { -(i as f32) } * k * 0.8;
            p.fill_rect(cx - w / 2.0, y + dy, w, (k * 0.8).max(1.0), THUMB);
        }
    }
}

/// The grid, the recent row and the Special Characters list.
pub(super) fn paint_canvas(
    f: &DocForm,
    id: &str,
    r: [f32; 4],
    p: &mut dyn Painter,
    font: &Font,
) -> bool {
    if !handles(f.kind) {
        return false;
    }
    let Some(st) = f.r29_state() else {
        return false;
    };
    let fam = f.r29_font();
    let glyph_size = font.size * 1.75;
    let glyph = |p: &mut dyn Painter, c: char, family: &str, cell: [f32; 4], ink: Rgba| {
        let fam = if family.is_empty() {
            "Segoe UI"
        } else {
            family
        };
        let (w, h) = st
            .widths
            .iter()
            .find(|(wf, wc, ..)| wf == family && *wc == c)
            .map_or((glyph_size * 0.6, glyph_size * 1.33), |x| (x.2, x.3));
        let gf = Font {
            family: fam,
            size: glyph_size,
            weight: 400,
            italic: false,
            underline: false,
        };
        p.text_font(
            &c.to_string(),
            (cell[0] + (cell[2] - w) / 2.0).round(),
            (cell[1] + (cell[3] - h) / 2.0).round(),
            &gf,
            ink,
        );
    };
    match id {
        "symGrid" => {
            let k = r[2] / 615.0;
            p.fill_rect(r[0], r[1], r[2], r[3], FRAME);
            p.fill_rect(r[0] + k, r[1] + k, r[2] - 2.0 * k, r[3] - 2.0 * k, WHITE);
            p.push_clip(r[0] + k, r[1] + k, BAR_X * k - k, r[3] - 2.0 * k);
            for row in 0..ROWS {
                for col in 0..COLS {
                    let i = (st.top + row) * COLS + col;
                    let cell = [
                        r[0] + (1.0 + col as f32 * PITCH_X) * k,
                        r[1] + (1.0 + row as f32 * PITCH_Y) * k,
                        (PITCH_X - 1.0) * k,
                        (PITCH_Y - 1.0) * k,
                    ];
                    let Some(&c) = st.chars.get(i) else { continue };
                    let chosen = i == st.sel;
                    if chosen {
                        p.fill_rect(
                            cell[0] + 2.0 * k,
                            cell[1] + 2.0 * k,
                            cell[2] - 3.0 * k,
                            cell[3] - 3.0 * k,
                            SEL,
                        );
                        if st.grid_focus {
                            dotted(p, [cell[0] + k, cell[1] + k, cell[2] - k, cell[3] - k]);
                        }
                    }
                    glyph(p, c, &fam, cell, if chosen { WHITE } else { INK });
                }
            }
            // Cell lines.
            for col in 1..COLS {
                let x = (r[0] + (col as f32 * PITCH_X + 1.0) * k).round() - 1.0;
                p.fill_rect(x, r[1] + k, k.round().max(1.0), r[3] - 2.0 * k, LINE);
            }
            for row in 1..=ROWS {
                let y = (r[1] + (row as f32 * PITCH_Y + 1.0) * k).round() - 1.0;
                p.fill_rect(r[0] + k, y, (BAR_X - 2.0) * k, k.round().max(1.0), LINE);
            }
            p.pop_clip();
            let total = st.chars.len().div_ceil(COLS);
            paint_bar(
                p,
                [r[0] + BAR_X * k, r[1] + k, BAR_W * k, r[3] - 2.0 * k],
                k,
                st.top,
                total,
                ROWS,
            );
            true
        }
        "symRecent" => {
            let k = r[2] / 596.0;
            p.fill_rect(r[0], r[1], r[2], r[3], FRAME);
            p.fill_rect(r[0] + k, r[1] + k, r[2] - 2.0 * k, r[3] - 2.0 * k, WHITE);
            for col in 0..COLS {
                let cell = [
                    r[0] + (1.0 + col as f32 * PITCH_X) * k,
                    r[1] + k,
                    (PITCH_X - 1.0) * k,
                    r[3] - 2.0 * k,
                ];
                if col > 0 {
                    p.fill_rect(
                        cell[0] - k,
                        r[1] + k,
                        k.round().max(1.0),
                        r[3] - 2.0 * k,
                        LINE,
                    );
                }
                if let Some((c, family)) = st.recent.get(col) {
                    glyph(p, *c, family, cell, INK);
                }
            }
            true
        }
        "symSpecial" => {
            let k = r[2] / 617.0;
            p.fill_rect(r[0], r[1], r[2], r[3], FRAME);
            p.fill_rect(r[0] + k, r[1] + k, r[2] - 2.0 * k, r[3] - 2.0 * k, WHITE);
            p.push_clip(r[0] + k, r[1] + k, SPEC_BAR_X * k, r[3] - 2.0 * k);
            let line = font.size * 1.33;
            for (row, (c, _, en, keys)) in SPECIALS.iter().enumerate().skip(st.spec_top) {
                let y = r[1] + (SPEC_TOP + (row - st.spec_top) as f32 * SPEC_ROW) * k;
                if y > r[1] + r[3] {
                    break;
                }
                let rh = SPEC_ROW * k;
                let chosen = row == st.spec_sel;
                if chosen {
                    p.fill_rect(r[0] + 2.0 * k, y, (SPEC_BAR_X - 3.0) * k, rh, SEL);
                }
                let ink = if chosen { WHITE } else { INK };
                let ty = (y + (rh - line) / 2.0).round();
                let g = special_glyph(*c);
                let gw = g.chars().count() as f32 * font.size * 0.5;
                p.text_font(&g, r[0] + 38.0 * k - gw / 2.0, ty, font, ink);
                let name = f
                    .preview
                    .get(row)
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| (*en).to_owned());
                p.text_font(&name, r[0] + 78.0 * k, ty, font, ink);
                p.text_font(keys, r[0] + 300.0 * k, ty, font, ink);
            }
            p.pop_clip();
            paint_bar(
                p,
                [
                    r[0] + SPEC_BAR_X * k,
                    r[1] + k,
                    (617.0 - SPEC_BAR_X - 2.0) * k,
                    r[3] - 2.0 * k,
                ],
                k,
                st.spec_top,
                SPECIALS.len(),
                SPEC_ROWS,
            );
            true
        }
        _ => false,
    }
}

/// The dotted focus rectangle of the chosen cell.
fn dotted(p: &mut dyn Painter, r: [f32; 4]) {
    let ink = Rgba(0, 0, 0, 255);
    let mut x = r[0];
    while x < r[0] + r[2] {
        p.fill_rect(x.round(), r[1].round(), 1.0, 1.0, ink);
        p.fill_rect(x.round(), (r[1] + r[3] - 1.0).round(), 1.0, 1.0, ink);
        x += 2.0;
    }
    let mut y = r[1];
    while y < r[1] + r[3] {
        p.fill_rect(r[0].round(), y.round(), 1.0, 1.0, ink);
        p.fill_rect((r[0] + r[2] - 1.0).round(), y.round(), 1.0, 1.0, ink);
        y += 2.0;
    }
}

/// Translated names of the special characters (kept in `preview` for painting).
pub(super) fn special_names(s: &Strings) -> Vec<String> {
    SPECIALS.iter().map(|(_, k, en, _)| t(s, k, en)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_code_pages() {
        assert_eq!(unicode_name('€'), "Euro Sign");
        assert_eq!(unicode_name('ơ'), "Latin Small Letter O With Horn");
        assert_eq!(cp1252_byte('€'), Some(0x80));
        assert_eq!(cp1252_byte('é'), Some(0xE9));
        assert!(is_symbol_font("wingdings 2"));
        assert!(!is_symbol_font("Calibri"));
    }
}
