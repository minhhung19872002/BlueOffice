//! BlueEditor round 11: every property of a form field as the reference editor's field
//! Properties dialog shows it (General / Appearance / Position / Options / Format / Validate /
//! Calculate / Actions), read from and written back to the field and its widget
//! (ISO 32000-1 §12.7 interactive forms, §12.5.6.19 widget annotations, §12.6 actions), and the
//! design tools around it: tab order (`/Tabs`, §12.5 Table 30), alignment, centring and sizes of
//! several widgets.
//!
//! Format, Validate and Calculate are the usual Acrobat form JavaScript calls (`AFNumber_Format`,
//! `AFPercent_Format`, `AFDate_FormatEx`, `AFTime_FormatEx`, `AFSpecial_Format`,
//! `AFRange_Validate`, `AFSimple_Calculate`) in `/AA /F /K /V /C` (§12.6.3 Table 196), which
//! other readers run as they are.
// Field names follow the dialog; each struct documents its fields as a whole.
#![allow(missing_docs)]
use crate::annot::{nums, text_obj};
use crate::forms::{FieldKind, FormField};
use crate::{resolve, text_string, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};

fn n(v: f32) -> String {
    crate::objects::num(v)
}

/// How a field's value is shown (Format tab).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldFormat {
    /// As typed.
    #[default]
    None,
    /// Number: decimals, separator style (0 `1,234.56`, 1 `1234.56`, 2 `1.234,56`,
    /// 3 `1234,56`, 4 `1'234.56`), currency symbol (empty: none), parentheses, red.
    Number {
        decimals: u8,
        sep: u8,
        currency: String,
        parens: bool,
        red: bool,
    },
    /// Percentage: decimals and separator style.
    Percent { decimals: u8, sep: u8 },
    /// Date with its format (`m/d/yyyy`).
    Date(String),
    /// Time: 0 `HH:MM`, 1 `h:MM tt`, 2 `HH:MM:ss`, 3 `h:MM:ss tt`.
    Time(u8),
    /// Special: 0 Zip Code, 1 Zip Code+4, 2 Phone Number, 3 Social Security Number;
    /// with a mask: Arbitrary Mask.
    Special(u8, String),
    /// Custom format and keystroke scripts.
    Custom { format: String, keystroke: String },
}

/// Validation of a field's value (Validate tab).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldValidate {
    /// Not validated.
    #[default]
    None,
    /// In range: from / to (`None`: no bound).
    Range(Option<f64>, Option<f64>),
    /// Custom validation script.
    Script(String),
}

/// How a field's value is calculated (Calculate tab).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldCalc {
    /// Not calculated.
    #[default]
    None,
    /// `SUM` / `PRD` / `AVG` / `MIN` / `MAX` of the named fields.
    Simple(String, Vec<String>),
    /// Simplified field notation (`a + b * 2`).
    Notation(String),
    /// Custom calculation script.
    Script(String),
}

/// What an action does (Actions tab, §12.6.4).
#[derive(Debug, Clone, PartialEq)]
pub enum FieldActionKind {
    /// Execute a menu item (`/Named`).
    MenuItem(String),
    /// Go to a page view (0-based page).
    GoTo(usize),
    /// Import form data from a file.
    ImportData(String),
    /// Open a web link.
    WebLink(String),
    /// Open / execute a file.
    OpenFile(String),
    /// Reset a form.
    ResetForm,
    /// Run a JavaScript.
    JavaScript(String),
    /// Show (false) or hide (true) a field.
    ShowHide(String, bool),
    /// Submit a form to an address.
    Submit(String),
    /// An action of another kind (`/S`), or one with a target we do not show: kept as it is.
    Other { name: String, action: Dictionary },
}

/// One action of a field: its trigger (`U` Mouse Up, `D` Mouse Down, `E` Mouse Enter,
/// `X` Mouse Exit, `Fo` On Receiving Focus, `Bl` On Losing Focus) and what it does.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldAction {
    pub trigger: String,
    pub kind: FieldActionKind,
}

/// Every property of a field the Properties dialog shows.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldProps {
    /// Partial name (`/T`).
    pub name: String,
    /// Tooltip (`/TU`).
    pub tooltip: String,
    /// 0 Visible, 1 Hidden, 2 Visible but doesn't print, 3 Hidden but printable.
    pub visibility: u8,
    /// 0 / 90 / 180 / 270 (`/MK /R`).
    pub rotation: u16,
    pub read_only: bool,
    pub required: bool,
    /// Locked (annotation flag 8): the field cannot be moved or changed in design.
    pub locked: bool,
    /// Line style: 0 Solid, 1 Dashed, 2 Beveled, 3 Inset, 4 Underline.
    pub line_style: u8,
    /// Border width: 0 none, 1 thin, 2 medium, 3 thick.
    pub thickness: u8,
    /// Border / fill colour (`None`: no colour).
    pub border_color: Option<[f32; 3]>,
    pub fill_color: Option<[f32; 3]>,
    /// Font size (0: auto).
    pub font_size: f32,
    pub text_color: [f32; 3],
    /// Font name as listed (Helvetica, Times Roman, Courier…).
    pub font: String,
    pub rtl: bool,
    /// Widget box in PDF user space (left, bottom, right, top).
    pub rect: [f32; 4],
    /// Alignment: 0 left, 1 centre, 2 right (`/Q`).
    pub align: u8,
    /// Default value (`/DV`).
    pub default_value: String,
    pub scroll: bool,
    pub rich: bool,
    /// Maximum characters (0: no limit).
    pub max_len: u32,
    pub password: bool,
    pub file_select: bool,
    pub spell_check: bool,
    pub comb: bool,
    pub multiline: bool,
    /// Choices (combo / list boxes).
    pub options: Vec<String>,
    /// What each choice stands for in the form's data, one per option.
    pub exports: Vec<String>,
    /// Combo box: custom text allowed; list box: several choices; both: sorted, commit at once.
    pub editable: bool,
    pub multi_select: bool,
    pub sort: bool,
    pub commit_now: bool,
    /// Check box / radio button: export value and checked by default.
    pub export_value: String,
    pub default_on: bool,
    /// Push button caption.
    pub caption: String,
    /// Push button caption while pressed (`/MK /AC`) and under the pointer (`/MK /RC`).
    pub caption_down: String,
    pub caption_over: String,
    /// Push button: where the caption goes (`/MK /TP`): 0 no picture, 1 picture only,
    /// 2 caption below, 3 above, 4 right, 5 left of the picture, 6 over it.
    pub layout: u8,
    /// What a click shows (`/H`): 0 nothing, 1 inverted, 2 outlined, 3 pushed.
    pub highlight: u8,
    /// Check box / radio button mark: 0 check, 1 circle, 2 cross, 3 diamond, 4 square, 5 star.
    pub mark: u8,
    /// Radio buttons with the same export value go on together.
    pub unison: bool,
    pub format: FieldFormat,
    pub validate: FieldValidate,
    pub calculate: FieldCalc,
    pub actions: Vec<FieldAction>,
}

impl Default for FieldProps {
    fn default() -> Self {
        Self {
            name: String::new(),
            tooltip: String::new(),
            visibility: 0,
            rotation: 0,
            read_only: false,
            required: false,
            locked: false,
            line_style: 0,
            thickness: 0,
            border_color: None,
            fill_color: None,
            font_size: 0.0,
            text_color: [0.0; 3],
            font: "Helvetica".into(),
            rtl: false,
            rect: [0.0; 4],
            align: 0,
            default_value: String::new(),
            scroll: true,
            rich: false,
            max_len: 0,
            password: false,
            file_select: false,
            spell_check: true,
            comb: false,
            multiline: false,
            options: Vec::new(),
            exports: Vec::new(),
            editable: false,
            multi_select: false,
            sort: false,
            commit_now: false,
            export_value: "Yes".into(),
            default_on: false,
            caption: String::new(),
            caption_down: String::new(),
            caption_over: String::new(),
            layout: 0,
            highlight: 1,
            mark: 0,
            unison: false,
            format: FieldFormat::None,
            validate: FieldValidate::None,
            calculate: FieldCalc::None,
            actions: Vec::new(),
        }
    }
}

/// Font names offered (the standard 14 families; §9.6.2.2) and their `/DA` resource names.
pub const FIELD_FONTS: [(&str, &str); 12] = [
    ("Times Roman", "TiRo"),
    ("Times Bold", "TiBo"),
    ("Times Italic", "TiIt"),
    ("Times BoldItalic", "TiBI"),
    ("Helvetica", "Helv"),
    ("Helvetica Bold", "HeBo"),
    ("Helvetica Oblique", "HeOb"),
    ("Helvetica BoldOblique", "HeBO"),
    ("Courier", "Cour"),
    ("Courier Bold", "CoBo"),
    ("Courier Oblique", "CoOb"),
    ("Courier BoldOblique", "CoBO"),
];

/// Date formats of the Format tab.
pub const DATE_FORMATS: [&str; 18] = [
    "m/d",
    "m/d/yy",
    "m/d/yyyy",
    "mm/dd/yy",
    "mm/dd/yyyy",
    "mm/yy",
    "mm/yyyy",
    "d-mmm",
    "d-mmm-yy",
    "d-mmm-yyyy",
    "dd-mmm-yy",
    "dd-mmm-yyyy",
    "yy-mm-dd",
    "yyyy-mm-dd",
    "mmm-yy",
    "mmmm-yy",
    "mmm d, yyyy",
    "mmmm d, yyyy",
];

/// Calculation operators of the Calculate tab (`AFSimple_Calculate` names).
pub const CALC_OPS: [&str; 5] = ["SUM", "PRD", "AVG", "MIN", "MAX"];

/// Action triggers in the Actions tab's order.
pub const TRIGGERS: [&str; 6] = ["U", "D", "E", "X", "Fo", "Bl"];

pub(crate) fn get<'a>(
    doc: &'a crate::store::Document,
    d: &'a Dictionary,
    k: &[u8],
) -> Option<&'a Object> {
    d.get(k).ok().map(|o| resolve(doc, o))
}

pub(crate) fn obj_text(o: &Object) -> String {
    match o {
        Object::String(s, _) => text_string(s),
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

pub(crate) fn color_of(o: Option<&Object>) -> Option<[f32; 3]> {
    let a = o?.as_array().ok()?;
    let v: Vec<f32> = a.iter().filter_map(|x| x.as_float().ok()).collect();
    match v.as_slice() {
        [g] => Some([*g, *g, *g]),
        [r, g, b] => Some([*r, *g, *b]),
        [c, m, y, k] => Some([
            (1.0 - c) * (1.0 - k),
            (1.0 - m) * (1.0 - k),
            (1.0 - y) * (1.0 - k),
        ]),
        _ => None,
    }
}

/// Size, colour and font of a `/DA` string (`/Helv 12 Tf 0 0 1 rg`).
pub(crate) fn parse_da(da: &str) -> (String, f32, [f32; 3]) {
    let parts: Vec<&str> = da.split_whitespace().collect();
    let mut font = "Helvetica".to_owned();
    let mut size = 0.0;
    let mut color = [0.0; 3];
    for (i, p) in parts.iter().enumerate() {
        let num = |k: usize| -> f32 {
            i.checked_sub(k)
                .and_then(|j| parts.get(j))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0)
        };
        match *p {
            "Tf" => {
                size = num(1);
                if let Some(res) = i.checked_sub(2).and_then(|j| parts.get(j)) {
                    let res = res.trim_start_matches('/');
                    if let Some((name, _)) = FIELD_FONTS.iter().find(|(_, r)| *r == res) {
                        (*name).clone_into(&mut font);
                    } else if !res.is_empty() {
                        res.clone_into(&mut font);
                    }
                }
            }
            "g" => {
                let g = num(1);
                color = [g, g, g];
            }
            "rg" => color = [num(3), num(2), num(1)],
            "k" => {
                let (c, m, y, k) = (num(4), num(3), num(2), num(1));
                color = [
                    (1.0 - c) * (1.0 - k),
                    (1.0 - m) * (1.0 - k),
                    (1.0 - y) * (1.0 - k),
                ];
            }
            _ => {}
        }
    }
    (font, size, color)
}

fn js_of(doc: &crate::store::Document, a: &Dictionary) -> Option<String> {
    match get(doc, a, b"JS")? {
        Object::String(s, _) => Some(text_string(s)),
        Object::Stream(s) => crate::filters::stream_bytes(doc, s)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        _ => None,
    }
}

/// Arguments of the first `name(...)` call in `js`, split at top-level commas, quotes removed.
fn call_args(js: &str, name: &str) -> Option<Vec<String>> {
    let at = js.find(name)? + name.len();
    let rest = js.get(at..)?.trim_start();
    let rest = rest.strip_prefix('(')?;
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut args = Vec::new();
    let mut cur = String::new();
    // Blanks outside quotes count only between two unquoted parts.
    let mut blanks = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else if c == '\\' {
                cur.push(unescaped(&mut chars)?);
            } else {
                cur.push(c);
            }
            continue;
        }
        if c.is_whitespace() {
            blanks.push(c);
            continue;
        }
        let gap = std::mem::take(&mut blanks);
        match c {
            '"' | '\'' => quote = Some(c),
            ')' if depth == 0 => {
                args.push(cur);
                return Some(args);
            }
            ',' if depth == 0 => args.push(std::mem::take(&mut cur)),
            c => {
                if !cur.is_empty() {
                    cur.push_str(&gap);
                }
                match c {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
                cur.push(c);
            }
        }
    }
    None
}

/// The character of a script's escape sequence, after its backslash.
fn unescaped(chars: &mut std::str::Chars<'_>) -> Option<char> {
    let len = match chars.next()? {
        'n' => return Some('\n'),
        'r' => return Some('\r'),
        't' => return Some('\t'),
        'u' => 4,
        'x' => 2,
        c => return Some(c),
    };
    let hex: String = chars.by_ref().take(len).collect();
    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
}

fn js_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn format_from_js(f: &str, k: &str) -> FieldFormat {
    if let Some(a) = call_args(f, "AFNumber_Format") {
        let num = |i: usize| a.get(i).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
        let neg = num(2);
        return FieldFormat::Number {
            decimals: num(0),
            sep: num(1),
            currency: a.get(4).cloned().unwrap_or_default(),
            parens: neg >= 2,
            red: neg == 1 || neg == 3,
        };
    }
    if let Some(a) = call_args(f, "AFPercent_Format") {
        let num = |i: usize| a.get(i).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
        return FieldFormat::Percent {
            decimals: num(0),
            sep: num(1),
        };
    }
    if let Some(a) = call_args(f, "AFDate_FormatEx") {
        return FieldFormat::Date(a.first().cloned().unwrap_or_default());
    }
    if let Some(a) = call_args(f, "AFTime_Format") {
        return FieldFormat::Time(a.first().and_then(|s| s.parse().ok()).unwrap_or(0));
    }
    if let Some(a) = call_args(k, "AFSpecial_KeystrokeEx") {
        return FieldFormat::Special(4, a.first().cloned().unwrap_or_default());
    }
    if let Some(a) = call_args(f, "AFSpecial_Format") {
        return FieldFormat::Special(
            a.first().and_then(|s| s.parse().ok()).unwrap_or(0),
            String::new(),
        );
    }
    if f.trim().is_empty() && k.trim().is_empty() {
        FieldFormat::None
    } else {
        FieldFormat::Custom {
            format: f.to_owned(),
            keystroke: k.to_owned(),
        }
    }
}

/// The format and keystroke scripts of a format.
#[must_use]
pub fn format_scripts(f: &FieldFormat) -> (String, String) {
    match f {
        FieldFormat::None => (String::new(), String::new()),
        FieldFormat::Number {
            decimals,
            sep,
            currency,
            parens,
            red,
        } => {
            let neg = u8::from(*red) + 2 * u8::from(*parens);
            let args = format!(
                "{decimals}, {sep}, {neg}, 0, \"{}\", true",
                js_str(currency)
            );
            (
                format!("AFNumber_Format({args});"),
                format!("AFNumber_Keystroke({args});"),
            )
        }
        FieldFormat::Percent { decimals, sep } => (
            format!("AFPercent_Format({decimals}, {sep});"),
            format!("AFPercent_Keystroke({decimals}, {sep});"),
        ),
        FieldFormat::Date(d) => (
            format!("AFDate_FormatEx(\"{}\");", js_str(d)),
            format!("AFDate_KeystrokeEx(\"{}\");", js_str(d)),
        ),
        FieldFormat::Time(t) => (
            format!("AFTime_Format({t});"),
            format!("AFTime_Keystroke({t});"),
        ),
        FieldFormat::Special(4, mask) => (
            String::new(),
            format!("AFSpecial_KeystrokeEx(\"{}\");", js_str(mask)),
        ),
        FieldFormat::Special(k, _) => (
            format!("AFSpecial_Format({k});"),
            format!("AFSpecial_Keystroke({k});"),
        ),
        FieldFormat::Custom { format, keystroke } => (format.clone(), keystroke.clone()),
    }
}

/// An example of the format, as the dialog shows under its options.
#[must_use]
pub fn format_example(f: &FieldFormat) -> String {
    fn group(int: &str, sep: char) -> String {
        let mut out = String::new();
        for (i, c) in int.chars().enumerate() {
            if i > 0 && (int.len() - i).is_multiple_of(3) {
                out.push(sep);
            }
            out.push(c);
        }
        out
    }
    let number = |v: f64, decimals: u8, sep: u8| {
        let s = format!("{v:.*}", usize::from(decimals));
        let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
        let (g, d) = match sep {
            0 => (Some(','), '.'),
            1 => (None, '.'),
            2 => (Some('.'), ','),
            3 => (None, ','),
            _ => (Some('\''), '.'),
        };
        let mut out = g.map_or_else(|| int.to_owned(), |g| group(int, g));
        if !frac.is_empty() {
            out.push(d);
            out.push_str(frac);
        }
        out
    };
    match f {
        FieldFormat::Number {
            decimals,
            sep,
            currency,
            ..
        } => format!("{currency}{}", number(4123.03, *decimals, *sep)),
        FieldFormat::Percent { decimals, sep } => {
            format!("{}%", number(412_303.45, *decimals, *sep))
        }
        FieldFormat::Date(d) => d
            .replace("yyyy", "2026")
            .replace("yy", "26")
            .replace("mmmm", "November")
            .replace("mmm", "Nov")
            .replace("mm", "11")
            .replace("dd", "17")
            .replace('d', "17")
            .replace('m', "11"),
        FieldFormat::Time(t) => ["13:27", "1:27 pm", "13:27:00", "1:27:00 pm"]
            .get(usize::from(*t))
            .copied()
            .unwrap_or("13:27")
            .to_owned(),
        _ => String::new(),
    }
}

pub(crate) fn action_of(
    doc: &crate::store::Document,
    a: &Dictionary,
    pages: &[ObjectId],
) -> Option<FieldActionKind> {
    let s = get(doc, a, b"S")?.as_name().ok()?;
    Some(match s {
        b"Named" => FieldActionKind::MenuItem(get(doc, a, b"N").map(obj_text).unwrap_or_default()),
        b"GoTo" => {
            let d = get(doc, a, b"D")?.as_array().ok()?;
            let p = d.first()?.as_reference().ok()?;
            FieldActionKind::GoTo(pages.iter().position(|x| *x == p)?)
        }
        b"ImportData" => {
            FieldActionKind::ImportData(get(doc, a, b"F").map(obj_text).unwrap_or_default())
        }
        b"URI" => FieldActionKind::WebLink(get(doc, a, b"URI").map(obj_text).unwrap_or_default()),
        b"Launch" => FieldActionKind::OpenFile(get(doc, a, b"F").map(obj_text).unwrap_or_default()),
        b"ResetForm" => FieldActionKind::ResetForm,
        b"JavaScript" => FieldActionKind::JavaScript(js_of(doc, a).unwrap_or_default()),
        b"Hide" => FieldActionKind::ShowHide(
            get(doc, a, b"T").map(obj_text).unwrap_or_default(),
            get(doc, a, b"H")
                .and_then(|h| h.as_bool().ok())
                .unwrap_or(true),
        ),
        b"SubmitForm" => {
            let f = get(doc, a, b"F");
            let url = match f {
                Some(Object::Dictionary(d)) => get(doc, d, b"F").map(obj_text).unwrap_or_default(),
                Some(o) => obj_text(o),
                None => String::new(),
            };
            FieldActionKind::Submit(url)
        }
        _ => return None,
    })
}

pub(crate) fn action_dict(k: &FieldActionKind, pages: &[ObjectId]) -> Dictionary {
    let mut d = Dictionary::new();
    d.set("Type", Object::Name(b"Action".to_vec()));
    let mut s = |name: &[u8]| d.set("S", Object::Name(name.to_vec()));
    match k {
        FieldActionKind::MenuItem(n) => {
            s(b"Named");
            d.set("N", Object::Name(n.as_bytes().to_vec()));
        }
        FieldActionKind::GoTo(p) => {
            s(b"GoTo");
            if let Some(id) = pages.get(*p) {
                d.set(
                    "D",
                    vec![Object::Reference(*id), Object::Name(b"Fit".to_vec())],
                );
            }
        }
        FieldActionKind::ImportData(f) => {
            s(b"ImportData");
            d.set("F", text_obj(f));
        }
        FieldActionKind::WebLink(u) => {
            s(b"URI");
            d.set(
                "URI",
                Object::String(u.as_bytes().to_vec(), lopdf::StringFormat::Literal),
            );
        }
        FieldActionKind::OpenFile(f) => {
            s(b"Launch");
            d.set("F", text_obj(f));
        }
        FieldActionKind::ResetForm => s(b"ResetForm"),
        FieldActionKind::JavaScript(js) => {
            s(b"JavaScript");
            d.set("JS", text_obj(js));
        }
        FieldActionKind::ShowHide(t, h) => {
            s(b"Hide");
            d.set("T", text_obj(t));
            d.set("H", *h);
        }
        FieldActionKind::Submit(u) => {
            s(b"SubmitForm");
            let mut f = Dictionary::new();
            f.set("FS", Object::Name(b"URL".to_vec()));
            f.set("F", text_obj(u));
            d.set("F", f);
        }
        FieldActionKind::Other { action, .. } => return action.clone(),
    }
    d
}

fn js_action(js: &str) -> Object {
    let mut d = Dictionary::new();
    d.set("S", Object::Name(b"JavaScript".to_vec()));
    d.set("JS", text_obj(js));
    Object::Dictionary(d)
}

/// The script Acrobat-style readers keep for simplified field notation.
fn notation_script(expr: &str) -> String {
    format!(
        "/** BVCALC {expr} EVCALC **/ event.value = AFSimpleCalc(\"{}\");",
        js_str(expr)
    )
}

const BIT_READ_ONLY: i64 = 1;
const BIT_REQUIRED: i64 = 1 << 1;
const BIT_MULTILINE: i64 = 1 << 12;
const BIT_PASSWORD: i64 = 1 << 13;
const BIT_EDIT: i64 = 1 << 18;
const BIT_SORT: i64 = 1 << 19;
const BIT_FILE_SELECT: i64 = 1 << 20;
const BIT_MULTI_SELECT: i64 = 1 << 21;
const BIT_NO_SPELL: i64 = 1 << 22;
const BIT_NO_SCROLL: i64 = 1 << 23;
const BIT_COMB: i64 = 1 << 24;
const BIT_RICH: i64 = 1 << 25;
const BIT_COMMIT: i64 = 1 << 26;

#[path = "field_write31.rs"]
mod write31;

impl PdfDocument {
    fn attr(&self, f: &FormField, key: &[u8]) -> Option<Object> {
        // The widget first (a merged field / widget), then the field and its parents.
        let mut cur = f.widget;
        for _ in 0..32 {
            let d = self.doc.get_dictionary(cur).ok()?;
            if let Some(v) = get(&self.doc, d, key).filter(|v| !matches!(v, Object::Null)) {
                return Some(v.clone());
            }
            cur = d.get(b"Parent").ok()?.as_reference().ok()?;
        }
        None
    }

    /// Every property of the field of widget `f`.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn field_props(&self, f: &FormField) -> FieldProps {
        let doc = &self.doc;
        let mut p = FieldProps::default();
        let field = doc.get_dictionary(f.field).ok();
        let widget = doc.get_dictionary(f.widget).ok();
        p.name = field
            .and_then(|d| get(doc, d, b"T"))
            .map_or_else(|| f.name.clone(), obj_text);
        p.tooltip = self
            .attr(f, b"TU")
            .map(|o| obj_text(&o))
            .unwrap_or_default();
        let flags = self
            .attr(f, b"Ff")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let aflags = widget
            .and_then(|d| get(doc, d, b"F"))
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(4);
        p.visibility = match (aflags & 2 != 0, aflags & 32 != 0, aflags & 4 != 0) {
            (true, _, _) => 1,
            (false, true, _) => 3,
            (false, false, true) => 0,
            (false, false, false) => 2,
        };
        p.locked = aflags & 128 != 0;
        p.read_only = flags & BIT_READ_ONLY != 0;
        p.required = flags & BIT_REQUIRED != 0;
        let mk = widget
            .and_then(|d| get(doc, d, b"MK"))
            .and_then(|o| o.as_dict().ok());
        p.rotation = mk
            .and_then(|m| get(doc, m, b"R"))
            .and_then(|o| o.as_i64().ok())
            .map_or(0, |r| u16::try_from(r.rem_euclid(360)).unwrap_or(0));
        p.border_color = color_of(mk.and_then(|m| get(doc, m, b"BC")));
        p.fill_color = color_of(mk.and_then(|m| get(doc, m, b"BG")));
        let bs = widget
            .and_then(|d| get(doc, d, b"BS"))
            .and_then(|o| o.as_dict().ok());
        p.line_style = match bs
            .and_then(|b| get(doc, b, b"S"))
            .and_then(|o| o.as_name().ok())
        {
            Some(b"D") => 1,
            Some(b"B") => 2,
            Some(b"I") => 3,
            Some(b"U") => 4,
            _ => 0,
        };
        let width = bs
            .and_then(|b| get(doc, b, b"W"))
            .and_then(|o| o.as_float().ok())
            .unwrap_or(if p.border_color.is_some() { 1.0 } else { 0.0 });
        p.thickness = if p.border_color.is_none() || width <= 0.0 {
            0
        } else if width < 1.5 {
            1
        } else if width < 2.5 {
            2
        } else {
            3
        };
        let da = self
            .attr(f, b"DA")
            .map(|o| obj_text(&o))
            .unwrap_or_default();
        let (font, size, color) = parse_da(&da);
        p.font = font;
        p.font_size = size;
        p.text_color = color;
        if let Some(r) = widget
            .and_then(|d| get(doc, d, b"Rect"))
            .and_then(|o| o.as_array().ok())
        {
            let v: Vec<f32> = r
                .iter()
                .filter_map(|o| resolve(doc, o).as_float().ok())
                .collect();
            if let [a, b, c, d] = v.as_slice() {
                p.rect = [a.min(*c), b.min(*d), a.max(*c), b.max(*d)];
            }
        }
        p.align = self
            .attr(f, b"Q")
            .and_then(|o| o.as_i64().ok())
            .map_or(0, |q| u8::try_from(q.clamp(0, 2)).unwrap_or(0));
        p.default_value = self
            .attr(f, b"DV")
            .map(|o| obj_text(&o))
            .unwrap_or_default();
        p.scroll = flags & BIT_NO_SCROLL == 0;
        p.rich = flags & BIT_RICH != 0;
        p.max_len = self
            .attr(f, b"MaxLen")
            .and_then(|o| o.as_i64().ok())
            .map_or(0, |m| u32::try_from(m.max(0)).unwrap_or(0));
        p.password = flags & BIT_PASSWORD != 0;
        p.file_select = flags & BIT_FILE_SELECT != 0;
        p.spell_check = flags & BIT_NO_SPELL == 0;
        p.comb = flags & BIT_COMB != 0;
        p.multiline = flags & BIT_MULTILINE != 0;
        p.options.clone_from(&f.options);
        p.editable = flags & BIT_EDIT != 0;
        p.multi_select = flags & BIT_MULTI_SELECT != 0;
        p.sort = flags & BIT_SORT != 0;
        p.commit_now = flags & BIT_COMMIT != 0;
        if let Some(on) = &f.on_state {
            p.export_value = String::from_utf8_lossy(on).into_owned();
        }
        p.default_on = self
            .attr(f, b"DV")
            .and_then(|o| o.as_name().ok().map(<[u8]>::to_vec))
            .is_some_and(|v| v != b"Off" && Some(&v) == f.on_state.as_ref());
        p.caption = mk
            .and_then(|m| get(doc, m, b"CA"))
            .map(obj_text)
            .unwrap_or_default();
        if f.kind == FieldKind::Button && p.caption.is_empty() {
            p.caption.clone_from(&f.value);
        }
        // Additional actions of the field (format, keystroke, validate, calculate) and of the
        // widget (mouse and focus triggers), §12.6.3.
        let aa = |id: ObjectId| {
            doc.get_dictionary(id)
                .ok()
                .and_then(|d| get(doc, d, b"AA"))
                .and_then(|o| o.as_dict().ok())
        };
        let script = |key: &[u8]| {
            [f.field, f.widget]
                .into_iter()
                .filter_map(aa)
                .find_map(|a| get(doc, a, key).and_then(|o| o.as_dict().ok()))
                .and_then(|a| js_of(doc, a))
                .unwrap_or_default()
        };
        p.format = format_from_js(&script(b"F"), &script(b"K"));
        let v = script(b"V");
        p.validate = if let Some(a) = call_args(&v, "AFRange_Validate") {
            let b = |i: usize| a.get(i).is_some_and(|s| s == "true");
            let x = |i: usize| a.get(i).and_then(|s| s.parse::<f64>().ok());
            FieldValidate::Range(x(1).filter(|_| b(0)), x(3).filter(|_| b(2)))
        } else if v.trim().is_empty() {
            FieldValidate::None
        } else {
            FieldValidate::Script(v)
        };
        let c = script(b"C");
        p.calculate = if let Some(i) = c.find("BVCALC") {
            let rest = &c[i + 6..];
            let end = rest.find("EVCALC").unwrap_or(rest.len());
            FieldCalc::Notation(rest[..end].trim().to_owned())
        } else if let Some((op, names)) = crate::forms11::parse_simple_calculate(&c) {
            FieldCalc::Simple(op, names)
        } else if c.trim().is_empty() {
            FieldCalc::None
        } else {
            FieldCalc::Script(c)
        };
        self.more_props(f, &mut p);
        p
    }

    /// Set how Tab moves through the fields of page `page`: `R` rows, `C` columns, `S` document
    /// structure, or `None` (unspecified: the order of `/Annots`, set by [`Self::set_field_order`]).
    ///
    /// # Errors
    /// When there is no such page.
    pub fn set_tab_order(&mut self, page: usize, order: Option<&str>) -> Result<(), String> {
        let id = self.pages.get(page).ok_or("no such page")?.id;
        self.begin("tab order");
        self.touch(id);
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            match order {
                Some(o) => d.set("Tabs", Object::Name(o.as_bytes().to_vec())),
                None => {
                    d.remove(b"Tabs");
                }
            }
        }
        self.commit();
        Ok(())
    }

    /// The tab order of page `page`: `R`, `C`, `S` or empty (unspecified).
    #[must_use]
    pub fn tab_order(&self, page: usize) -> String {
        self.pages
            .get(page)
            .and_then(|i| self.doc.get_dictionary(i.id).ok())
            .and_then(|d| d.get(b"Tabs").ok())
            .and_then(|t| t.as_name().ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default()
    }

    /// Order manually: the widgets `order` go first in page `page`'s `/Annots`, in that order,
    /// and the page's `/Tabs` is removed (one undo step).
    ///
    /// # Errors
    /// When there is no such page.
    pub fn set_field_order(&mut self, page: usize, order: &[FormField]) -> Result<(), String> {
        let id = self.pages.get(page).ok_or("no such page")?.id;
        let current: Vec<ObjectId> = self
            .doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
            .map(|o| resolve(&self.doc, o))
            .and_then(|o| o.as_array().ok())
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default();
        let mut out: Vec<ObjectId> = order
            .iter()
            .map(|f| f.widget)
            .filter(|w| current.contains(w))
            .collect();
        let rest: Vec<ObjectId> = current
            .iter()
            .copied()
            .filter(|w| !out.contains(w))
            .collect();
        out.extend(rest);
        self.begin("tab order");
        self.touch(id);
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            d.set(
                "Annots",
                out.into_iter().map(Object::Reference).collect::<Vec<_>>(),
            );
            d.remove(b"Tabs");
        }
        self.commit();
        Ok(())
    }

    /// Move and size widgets: each `(widget, rect)` gets the new box (PDF user space, left,
    /// bottom, right, top) and a redrawn appearance (one undo step).
    ///
    /// # Errors
    /// When a box is too small.
    pub fn set_field_rects(&mut self, moves: &[(FormField, [f32; 4])]) -> Result<(), String> {
        self.begin("arrange fields");
        let mut r = Ok(());
        for (f, rect) in moves {
            let mut p = self.field_props(f);
            p.rect = *rect;
            if let Err(e) = self.set_field_props(f, &p) {
                r = Err(e);
                break;
            }
        }
        self.commit();
        r
    }

    /// The box of widget `f` in PDF user space (left, bottom, right, top).
    #[must_use]
    pub fn field_rect(&self, f: &FormField) -> [f32; 4] {
        self.field_props(f).rect
    }

    /// The page's crop box (left, bottom, right, top) in PDF user space.
    #[must_use]
    pub fn page_box(&self, page: usize) -> [f32; 4] {
        self.pages.get(page).map_or([0.0; 4], |i| i.crop)
    }

    /// Delete widgets (and their fields when no widget is left): out of the pages' `/Annots`,
    /// the AcroForm's `/Fields` and their parents' `/Kids` (one undo step).
    ///
    /// # Errors
    /// When a page is missing.
    pub fn delete_fields(&mut self, fields: &[FormField]) -> Result<(), String> {
        let root = self
            .doc
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .map_err(|e| e.to_string())?;
        // The marks left of a cross reference lead past the ones that go.
        let mut refs = self.refs_of(&fields.iter().collect::<Vec<_>>());
        for g in &mut refs {
            g.marks.retain(|m| !fields.iter().any(|f| f.same_widget(m)));
        }
        let was = self.group_on12("delete fields");
        let mut r = Ok(());
        for f in fields {
            if let Err(e) = self.remove_annots(f.page, &[f.widget]) {
                r = Err(e);
            }
            let gone: Vec<ObjectId> = if f.field == f.widget {
                vec![f.widget]
            } else {
                let left = self
                    .form_fields()
                    .iter()
                    .filter(|x| x.field == f.field && x.widget != f.widget)
                    .count();
                if left == 0 {
                    vec![f.widget, f.field]
                } else {
                    vec![f.widget]
                }
            };
            self.edit.gone_parts.extend(&gone);
            // Out of the parents' kids and the AcroForm's fields.
            let mut holders: Vec<ObjectId> = gone
                .iter()
                .filter_map(|id| {
                    self.doc
                        .get_dictionary(*id)
                        .ok()?
                        .get(b"Parent")
                        .ok()?
                        .as_reference()
                        .ok()
                })
                .collect();
            let acro = self
                .doc
                .get_dictionary(root)
                .ok()
                .and_then(|c| c.get(b"AcroForm").ok().cloned());
            if let Some(Object::Reference(a)) = acro {
                holders.push(a);
            }
            for h in holders {
                self.touch(h);
                if let Ok(d) = self.doc.get_dictionary_mut(h) {
                    for key in [b"Kids".as_slice(), b"Fields".as_slice()] {
                        if let Ok(Object::Array(v)) = d.get_mut(key) {
                            v.retain(|o| o.as_reference().map_or(true, |x| !gone.contains(&x)));
                        }
                    }
                }
            }
            if !matches!(acro, Some(Object::Reference(_))) {
                self.touch(root);
                if let Ok(c) = self.doc.get_dictionary_mut(root) {
                    if let Ok(Object::Dictionary(a)) = c.get_mut(b"AcroForm") {
                        if let Ok(Object::Array(v)) = a.get_mut(b"Fields") {
                            v.retain(|o| o.as_reference().map_or(true, |x| !gone.contains(&x)));
                        }
                    }
                }
            }
        }
        if let Err(e) = self.rejoin_refs(&refs) {
            r = Err(e);
        }
        self.group_off12(was);
        r
    }
}

#[cfg(test)]
#[path = "field_keep31_tests.rs"]
mod keep31_tests;
#[cfg(test)]
#[path = "field_props_tests.rs"]
mod tests;
