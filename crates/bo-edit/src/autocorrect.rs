//! AutoCorrect as you type (CORE-AUTOCORR-001).
//!
//! After a character is typed, [`correct`] looks at the paragraph's index text
//! before the caret and proposes one [`Correction`]: replacement-list entries,
//! sentence / table-cell capitals, two initial capitals, typographic quotes,
//! dashes, ordinals, fractions, automatic lists and links. The rules are pure
//! functions over the text (byte offsets on char boundaries); [`Session::autocorrect`]
//! applies the result as its own transaction, so undo right after a correction
//! reverts only the correction and keeps the typed character.
//!
//! The default replacement and exception lists are BlueDoc's own; hosts may send
//! any list in [`AutoCorrectOptions`]. Formatting written by the rules uses
//! ECMA-376 Part 1 run properties: §17.3.2.42 vertAlign (ordinals), §17.16.22
//! hyperlink with §17.3.2.6 color / §17.3.2.40 u (links), §17.9 numbering (lists).

use crate::{para, para_clone, path_of, revisions, Result, Session, Tx};
use crate::{Op, Pos, Selection};
use bo_model::{Color, NumFormat, NumRef, RunProps, Underline, VertAlign};
use serde::{Deserialize, Serialize};

/// One replacement-list entry: `from` typed as a word (or ending in a symbol) becomes `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replacement {
    /// Text as typed. Without capitals it matches any case; with capitals only that case.
    pub from: String,
    /// Replacement text.
    pub to: String,
}

impl Replacement {
    fn new(from: &str, to: &str) -> Self {
        Replacement {
            from: from.to_owned(),
            to: to.to_owned(),
        }
    }
}

/// What AutoCorrect does as you type. Every flag defaults to on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoCorrectOptions {
    /// Master switch.
    pub enabled: bool,
    /// Apply the replacement list.
    pub replace_text: bool,
    /// Capital at the start of a sentence (and of a paragraph outside tables).
    pub capitalize_sentences: bool,
    /// Capital at the start of a table cell paragraph.
    pub capitalize_cells: bool,
    /// "THe" → "The".
    pub two_initial_caps: bool,
    /// Straight quotes → typographic quotes (“ ” ‘ ’).
    pub smart_quotes: bool,
    /// "a--b" → em dash, "a - b" / "a -- b" → en dash.
    pub dashes: bool,
    /// 1st, 2nd, 3rd, 4th… with the suffix raised.
    pub ordinals: bool,
    /// 1/2 → ½ and the other vulgar fractions.
    pub fractions: bool,
    /// "- ", "* ", "1. ", "1) ", "a. ", "a) " at a paragraph start start a list.
    pub auto_lists: bool,
    /// URLs and e-mail addresses become hyperlinks.
    pub auto_links: bool,
    /// Replacement list.
    pub entries: Vec<Replacement>,
    /// Abbreviations ending in a full stop after which no capital is forced.
    pub exceptions: Vec<String>,
    /// Words that keep two initial capitals.
    pub caps_exceptions: Vec<String>,
    /// English day names get their capital.
    pub capitalize_days: bool,
    /// "tHE" → "The" (caps lock on by accident).
    pub caps_lock: bool,
    /// A misspelt word with exactly one suggestion of the spelling checker is replaced by it
    /// (the host runs the checker).
    pub spelling_suggestions: bool,
    /// Show the AutoCorrect Options mark under a corrected word (view only).
    pub show_buttons: bool,
    /// `*Bold*` and `_italic_` with real formatting (off by default, as on the reference).
    pub bold_italic: bool,
    /// Automatic bulleted lists ("- ", "* " at a paragraph start; with [`Self::auto_lists`]).
    pub bulleted_lists: bool,
    /// Automatic numbered lists ("1. ", "a) " at a paragraph start; with [`Self::auto_lists`]).
    pub numbered_lists: bool,
    /// A line of three or more `-` `_` `=` `*` `~` `#` ended by Enter becomes a border (the
    /// host applies it).
    pub borders: bool,
    /// "+---+---+" ended by Enter becomes a table (the host applies it).
    pub tables: bool,
    /// Tab / Shift+Tab at the start of a paragraph set its first-line and left indents.
    pub tab_indent: bool,
    /// Words the replacement list and the spelling suggestions leave alone (Other
    /// Corrections of the Exceptions dialog).
    pub other_exceptions: Vec<String>,
    /// A sentence capital undone right away adds the abbreviation before it to
    /// [`Self::exceptions`] (First Letter: "Automatically add words to list").
    pub auto_add_first: bool,
    /// Two initial capitals undone right away add the word to [`Self::caps_exceptions`].
    pub auto_add_caps: bool,
    /// Other corrections undone right away add the word to [`Self::other_exceptions`].
    pub auto_add_other: bool,
    /// Enter after a list item that begins with formatted text before punctuation ("**Term**:
    /// …") starts the next item with that formatting until the same punctuation is typed
    /// (AutoFormat As You Type › Format beginning of list item like the one before; on).
    pub format_list_beginning: bool,
    /// A short line without closing punctuation followed by two Enters becomes Heading 1, after
    /// n Tabs Heading n+1 (Built-in Heading styles; off, as on the reference).
    pub builtin_headings: bool,
    /// A paragraph formatted by hand gets a style of its own based on the one it had (Define
    /// styles based on your formatting; off, as on the reference).
    pub define_styles: bool,
    /// Math AutoCorrect: replace the entries of [`Self::math_entries`] in equations.
    pub math_replace: bool,
    /// Use them in ordinary text too (off, as on the reference).
    pub math_outside: bool,
    /// What is replaced in equations: `\alpha` → α.
    pub math_entries: Vec<Replacement>,
    /// Recognized Functions: names set upright in equations.
    pub math_functions: Vec<String>,
}

impl Default for AutoCorrectOptions {
    fn default() -> Self {
        let math = bo_math::unicode_math::MathWords::default();
        AutoCorrectOptions {
            enabled: true,
            replace_text: true,
            capitalize_sentences: true,
            capitalize_cells: true,
            two_initial_caps: true,
            smart_quotes: true,
            dashes: true,
            ordinals: true,
            fractions: true,
            auto_lists: true,
            auto_links: true,
            entries: default_entries(),
            exceptions: DEFAULT_EXCEPTIONS.iter().map(|s| (*s).to_owned()).collect(),
            caps_exceptions: DEFAULT_CAPS_EXCEPTIONS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            capitalize_days: true,
            caps_lock: true,
            spelling_suggestions: true,
            show_buttons: true,
            bold_italic: false,
            bulleted_lists: true,
            numbered_lists: true,
            borders: true,
            tables: true,
            tab_indent: true,
            other_exceptions: Vec::new(),
            auto_add_first: true,
            auto_add_caps: true,
            auto_add_other: true,
            format_list_beginning: true,
            builtin_headings: false,
            define_styles: false,
            math_replace: true,
            math_outside: false,
            math_entries: math
                .entries
                .iter()
                .map(|(f, t)| Replacement::new(f, t))
                .collect(),
            math_functions: math.functions,
        }
    }
}

impl AutoCorrectOptions {
    /// The lists of Math AutoCorrect for an equation being typed.
    #[must_use]
    pub fn math_words(&self) -> bo_math::unicode_math::MathWords {
        let entries = self.math_entries.iter().filter(|_| self.math_replace);
        bo_math::unicode_math::MathWords {
            entries: entries.map(|e| (e.from.clone(), e.to.clone())).collect(),
            functions: self.math_functions.clone(),
        }
    }

    /// `word` is on the Other Corrections list (any case).
    #[must_use]
    pub fn is_other_exception(&self, word: &str) -> bool {
        self.other_exceptions
            .iter()
            .any(|x| x.eq_ignore_ascii_case(word) || x == word)
    }

    /// Options that only replace `from` with `to` as a word is ended (the spelling
    /// checker's single suggestion, [`AutoCorrectOptions::spelling_suggestions`]).
    #[must_use]
    pub fn only_replacement(from: &str, to: &str) -> Self {
        AutoCorrectOptions {
            enabled: true,
            replace_text: true,
            capitalize_sentences: false,
            capitalize_cells: false,
            two_initial_caps: false,
            smart_quotes: false,
            dashes: false,
            ordinals: false,
            fractions: false,
            auto_lists: false,
            auto_links: false,
            entries: vec![Replacement::new(from, to)],
            exceptions: Vec::new(),
            caps_exceptions: Vec::new(),
            capitalize_days: false,
            caps_lock: false,
            spelling_suggestions: false,
            show_buttons: false,
            bold_italic: false,
            bulleted_lists: false,
            numbered_lists: false,
            borders: false,
            tables: false,
            tab_indent: true,
            other_exceptions: Vec::new(),
            auto_add_first: false,
            auto_add_caps: false,
            auto_add_other: false,
            format_list_beginning: false,
            builtin_headings: false,
            define_styles: false,
            math_replace: false,
            math_outside: false,
            math_entries: Vec::new(),
            math_functions: Vec::new(),
        }
    }

    /// The misspelt word ending just before `typed` at the end of `head` (paragraph text up
    /// to the caret), when it is a whole word of letters.
    #[must_use]
    pub fn word_before(head: &str, typed: char) -> Option<&str> {
        if !is_delimiter(typed) {
            return None;
        }
        let body = head.strip_suffix(typed)?;
        let start = body
            .char_indices()
            .rev()
            .find(|(_, c)| !c.is_alphabetic())
            .map_or(0, |(i, c)| i + c.len_utf8());
        let w = &body[start..];
        (w.chars().count() >= 2).then_some(w)
    }
}

/// BlueDoc's default replacement list: symbols typed with ASCII, frequent English
/// typos and frequent Vietnamese misspellings (s/x, ch/tr, d/gi/r confusions).
pub fn default_entries() -> Vec<Replacement> {
    const LIST: &[(&str, &str)] = &[
        // Symbols.
        ("(c)", "©"),
        ("(r)", "®"),
        ("(tm)", "™"),
        ("...", "…"),
        ("-->", "→"),
        ("<--", "←"),
        ("<->", "↔"),
        ("==>", "⇒"),
        ("<==", "⇐"),
        ("<=>", "⇔"),
        ("+/-", "±"),
        ("=/=", "≠"),
        (":)", "☺"),
        (":(", "☹"),
        // English typos.
        ("teh", "the"),
        ("adn", "and"),
        ("taht", "that"),
        ("wiht", "with"),
        ("hte", "the"),
        ("recieve", "receive"),
        ("recieved", "received"),
        ("beleive", "believe"),
        ("seperate", "separate"),
        ("definately", "definitely"),
        ("occured", "occurred"),
        ("occurence", "occurrence"),
        ("untill", "until"),
        ("wich", "which"),
        ("becuase", "because"),
        ("thier", "their"),
        ("alot", "a lot"),
        ("accomodate", "accommodate"),
        ("acheive", "achieve"),
        ("adress", "address"),
        ("begining", "beginning"),
        ("calender", "calendar"),
        ("commitee", "committee"),
        ("enviroment", "environment"),
        ("goverment", "government"),
        ("independant", "independent"),
        ("neccessary", "necessary"),
        ("succesful", "successful"),
        ("tommorow", "tomorrow"),
        ("wierd", "weird"),
        ("doesnt", "doesn't"),
        ("didnt", "didn't"),
        ("isnt", "isn't"),
        ("wasnt", "wasn't"),
        // Vietnamese misspellings.
        ("chuẩn đoán", "chẩn đoán"),
        ("sắc xuất", "xác suất"),
        ("xác xuất", "xác suất"),
        ("suất sắc", "xuất sắc"),
        ("xuất xắc", "xuất sắc"),
        ("suất xứ", "xuất xứ"),
        ("bổ xung", "bổ sung"),
        ("chia xẻ", "chia sẻ"),
        ("sử lý", "xử lý"),
        ("xắp xếp", "sắp xếp"),
        ("sắp sếp", "sắp xếp"),
        ("sát nhập", "sáp nhập"),
        ("dò rỉ", "rò rỉ"),
        ("dành giật", "giành giật"),
        ("trinh phục", "chinh phục"),
        ("vô hình chung", "vô hình trung"),
        ("thăm quan", "tham quan"),
        ("nghành", "ngành"),
        ("ngiêm", "nghiêm"),
        ("ngĩa", "nghĩa"),
    ];
    LIST.iter().map(|(f, t)| Replacement::new(f, t)).collect()
}

/// Abbreviations after which the next word keeps its small letter.
pub const DEFAULT_EXCEPTIONS: &[&str] = &[
    // Vietnamese.
    "v.v.", "TP.", "Tp.", "Q.", "P.", "H.", "X.", "TT.", "GS.", "PGS.", "TS.", "ThS.", "BS.", "KS.",
    "CN.", "Tr.", "tr.", "St.", "Th.", "vd.", "VD.", "Đ.", "K.", "ĐT.", "NXB.", "Nxb.",
    // English.
    "e.g.", "i.e.", "etc.", "vs.", "cf.", "approx.", "Mr.", "Mrs.", "Ms.", "Dr.", "Prof.", "No.",
    "Fig.", "fig.", "p.", "pp.", "vol.", "Inc.", "Ltd.", "Co.", "Jr.", "Sr.", "a.m.", "p.m.",
    "Jan.", "Feb.", "Mar.", "Apr.", "Aug.", "Sep.", "Sept.", "Oct.", "Nov.", "Dec.",
];

/// Words that keep two initial capitals.
pub const DEFAULT_CAPS_EXCEPTIONS: &[&str] =
    &["IDs", "PCs", "CDs", "DVDs", "URLs", "APIs", "GPUs", "CPUs"];

/// The rule a correction comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    /// Replacement list.
    Replace,
    /// Capital at a sentence start.
    Capitalize,
    /// Capital at a table-cell start.
    CapitalizeCell,
    /// Two initial capitals.
    TwoCaps,
    /// Typographic quote.
    SmartQuote,
    /// En / em dash.
    Dash,
    /// Raised ordinal suffix.
    Ordinal,
    /// Vulgar fraction.
    Fraction,
    /// Automatic bulleted / numbered list.
    List,
    /// Automatic hyperlink.
    Link,
    /// Capital of an English day name ("monday" → "Monday").
    CapitalizeDay,
    /// Text typed with caps lock on by accident ("tHE" → "The").
    CapsLock,
    /// The spelling checker's only suggestion for a misspelt word.
    Spelling,
    /// `*bold*` / `_italic_` with real formatting.
    Emphasis,
}

/// One text change: bytes `start..end` of the index text become `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    /// Start byte.
    pub start: usize,
    /// End byte (exclusive).
    pub end: usize,
    /// New text.
    pub text: String,
    /// The new text is raised (§17.3.2.42 vertAlign superscript).
    pub superscript: bool,
}

/// List started by a typed marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoList {
    /// "- " / "* ".
    Bullet,
    /// "1." (`paren` = "1)").
    Decimal {
        /// Marker ends with ")".
        paren: bool,
    },
    /// "a." (`paren` = "a)").
    Letter {
        /// Marker ends with ")".
        paren: bool,
    },
}

/// What one typed character triggers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    /// Main rule (the first one that applied).
    pub rule: Rule,
    /// Text changes (non-overlapping, before the caret).
    pub edits: Vec<TextEdit>,
    /// Start a list: the marker `0..marker_end` is removed.
    pub list: Option<(AutoList, usize)>,
    /// Make `start..end` a hyperlink to the target.
    pub link: Option<(usize, usize, String)>,
    /// Make `start..end` (offsets after the edits) bold (`true`) or italic.
    pub emphasis: Option<(usize, usize, bool)>,
}

impl Correction {
    fn edit(rule: Rule, start: usize, end: usize, text: impl Into<String>) -> Self {
        Correction {
            rule,
            edits: vec![TextEdit {
                start,
                end,
                text: text.into(),
                superscript: false,
            }],
            list: None,
            link: None,
            emphasis: None,
        }
    }
}

/// Where the paragraph is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    /// Inside a table cell.
    pub in_table: bool,
    /// The paragraph is already a list item.
    pub list: bool,
}

/// Paragraph break pseudo-character for [`correct`] (Enter at the caret).
pub const ENTER: char = '\n';

/// Characters that end a word and trigger the word rules.
fn is_delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}')
}

fn is_opener(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '"' | '\'' | '“' | '‘' | '«' | '<')
}

fn is_closer(c: char) -> bool {
    matches!(
        c,
        ')' | ']' | '}' | '"' | '\'' | '”' | '’' | '»' | '>' | '.' | ',' | ';' | ':' | '!' | '?'
    )
}

/// Object placeholder of the index text (pictures, fields).
const OBJECT: char = '\u{FFFC}';

fn is_boundary(c: char) -> bool {
    c.is_whitespace() || c == OBJECT
}

/// `hay` ends with `needle` (letters compared by their lower case); returns the start byte.
fn ends_with_ci(hay: &str, needle: &str, exact: bool) -> Option<usize> {
    let mut h = hay.char_indices().rev();
    let mut start = hay.len();
    for n in needle.chars().rev() {
        let (i, c) = h.next()?;
        let same = if exact {
            c == n
        } else {
            c == n || c.to_lowercase().eq(n.to_lowercase())
        };
        if !same {
            return None;
        }
        start = i;
    }
    Some(start)
}

fn has_upper(s: &str) -> bool {
    s.chars().any(char::is_uppercase)
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// `to` in the case the user typed `typed` with (for entries written without capitals).
fn adapt_case(typed: &str, to: &str) -> String {
    let letters: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        to.to_uppercase()
    } else if letters.first().is_some_and(|c| c.is_uppercase()) {
        upper_first(to)
    } else {
        to.to_owned()
    }
}

/// Longest replacement-list entry ending at `end` of `text`; `symbols` selects entries
/// ending in a symbol (applied as soon as their last character is typed) or in a letter
/// or digit (applied when the word ends).
fn find_entry<'a>(
    text: &str,
    end: usize,
    entries: &'a [Replacement],
    symbols: bool,
) -> Option<(usize, &'a Replacement)> {
    let hay = &text[..end];
    let mut best: Option<(usize, &Replacement)> = None;
    for e in entries {
        let Some(last) = e.from.chars().last() else {
            continue;
        };
        if last.is_alphanumeric() == symbols || e.from.chars().count() < 2 && symbols {
            continue;
        }
        let Some(start) = ends_with_ci(hay, &e.from, has_upper(&e.from)) else {
            continue;
        };
        // Entries starting with a letter or digit start a word.
        let first_alnum = e.from.chars().next().is_some_and(char::is_alphanumeric);
        let before = hay[..start].chars().last();
        if first_alnum && before.is_some_and(|c| !is_boundary(c) && !is_opener(c)) {
            continue;
        }
        if best.is_none_or(|(s, _)| start < s) {
            best = Some((start, e));
        }
    }
    best
}

/// Propose the correction for `typed`, just typed before byte `caret` of the paragraph
/// index text `text` ([`ENTER`]: a paragraph break is being made at `caret`).
pub fn correct(
    text: &str,
    caret: usize,
    typed: char,
    ctx: &Context,
    opts: &AutoCorrectOptions,
) -> Option<Correction> {
    if !opts.enabled || caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let before = if typed == ENTER {
        &text[..caret]
    } else {
        let head = &text[..caret];
        if !head.ends_with(typed) {
            return None;
        }
        &head[..caret - typed.len_utf8()]
    };
    let at = before.len(); // byte where `typed` starts
    if typed == '"' || typed == '\'' {
        return opts.smart_quotes.then(|| smart_quote(before, typed));
    }
    if typed != ENTER && opts.replace_text {
        if let Some((start, e)) = find_entry(text, caret, &opts.entries, true)
            .filter(|(start, _)| !opts.is_other_exception(&text[*start..caret]))
        {
            let to = if has_upper(&e.from) {
                e.to.clone()
            } else {
                adapt_case(&text[start..caret], &e.to)
            };
            return Some(Correction::edit(Rule::Replace, start, caret, to));
        }
    }
    if typed != ENTER && !is_delimiter(typed) {
        return None;
    }
    // The token: non-blank text before the delimiter.
    let ts = before
        .char_indices()
        .rev()
        .find(|(_, c)| is_boundary(*c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let token = &before[ts..];
    if token.is_empty() {
        return None;
    }
    if opts.math_replace && opts.math_outside {
        // `\alpha` at the end of the text, as typed.
        let word = before.rfind('\\').map(|i| (i, &before[i..]));
        let found =
            word.and_then(|(i, w)| Some((i, opts.math_entries.iter().find(|e| e.from == w)?)));
        if let Some((start, e)) = found {
            return Some(Correction::edit(Rule::Replace, start, at, e.to.clone()));
        }
    }
    if let Some(c) = emphasis(before, typed, opts) {
        return Some(c);
    }
    if (typed == ' ' || typed == '\t') && opts.auto_lists && !ctx.list && ts == 0 {
        let wanted = |k: &AutoList| {
            if matches!(k, AutoList::Bullet) {
                opts.bulleted_lists
            } else {
                opts.numbered_lists
            }
        };
        if let Some(kind) = list_marker(token).filter(wanted) {
            return Some(Correction {
                rule: Rule::List,
                edits: Vec::new(),
                list: Some((kind, caret)),
                link: None,
                emphasis: None,
            });
        }
    }
    // The word inside the token, without surrounding punctuation.
    let lead: usize = token
        .chars()
        .take_while(|c| is_opener(*c))
        .map(char::len_utf8)
        .sum();
    let ws = ts + lead;
    let trail: usize = before[ws..]
        .chars()
        .rev()
        .take_while(|c| is_closer(*c))
        .map(char::len_utf8)
        .sum();
    let we = at - trail;
    if (typed.is_whitespace()) && opts.auto_links && we > ws {
        let w = &before[ws..we];
        if let Some(target) = link_target(w) {
            return Some(Correction {
                rule: Rule::Link,
                edits: Vec::new(),
                list: None,
                link: Some((ws, we, target)),
                emphasis: None,
            });
        }
    }
    if we <= ws {
        return None;
    }
    word_rules(text, before, ts, ws, we, typed, *ctx, opts)
}

#[allow(clippy::too_many_arguments)]
fn word_rules(
    text: &str,
    before: &str,
    ts: usize,
    ws: usize,
    we: usize,
    typed: char,
    ctx: Context,
    opts: &AutoCorrectOptions,
) -> Option<Correction> {
    let mut rule = None;
    let mut es = ws;
    let mut word = before[ws..we].to_owned();
    if opts.replace_text {
        if let Some((start, e)) = find_entry(text, we, &opts.entries, false)
            .filter(|(start, _)| !opts.is_other_exception(&text[*start..we]))
        {
            es = start;
            word = if has_upper(&e.from) {
                e.to.clone()
            } else {
                adapt_case(&text[start..we], &e.to)
            };
            rule = Some(Rule::Replace);
        }
    }
    if opts.fractions && rule.is_none() {
        if let Some(f) = fraction(&word) {
            return Some(Correction::edit(Rule::Fraction, ws, we, f));
        }
    }
    if opts.ordinals && rule.is_none() {
        if let Some(split) = ordinal_suffix(&word) {
            let mut c = Correction::edit(Rule::Ordinal, ws + split, we, &word[split..]);
            c.edits[0].superscript = true;
            return Some(c);
        }
    }
    if opts.two_initial_caps && !opts.caps_exceptions.iter().any(|x| x == &word) {
        if let Some(fixed) = two_caps(&word) {
            word = fixed;
            rule.get_or_insert(Rule::TwoCaps);
        }
    }
    if opts.caps_lock {
        if let Some(fixed) = caps_lock(&word) {
            word = fixed;
            rule.get_or_insert(Rule::CapsLock);
        }
    }
    if opts.capitalize_days && DAYS.contains(&word.as_str()) {
        word = upper_first(&word);
        rule.get_or_insert(Rule::CapitalizeDay);
    }
    // Sentence capital: the text before the edit is blank, or ends a sentence.
    let mut prefix = &before[..es];
    prefix = prefix.trim_end_matches(is_opener);
    let plain = word.chars().next().is_some_and(char::is_lowercase)
        && !word.chars().skip(1).any(char::is_uppercase)
        && !word.contains(['@', '/', '\\', '_'])
        && !has_inner_dot(&word)
        && !word.chars().any(|c| c.is_ascii_digit());
    // "a." / "a)" may be an enumeration: leave single letters before them alone.
    let marker = matches!(typed, '.' | ')') && word.chars().count() == 1;
    // A sentence that opens with a quotation mark keeps its first letter (the reference
    // leaves `"hi" it's` alone, BlueDoc round 8).
    // A quoted word closed before the space ("“hi” it’s") stays; an opening quote alone
    // ("“xin ") is still a sentence start.
    let quotes = ['"', '\'', '\u{201c}', '\u{2018}', '\u{ab}'];
    let closes = ['"', '\'', '\u{201d}', '\u{2019}', '\u{bb}'];
    let quoted = word.starts_with(quotes)
        || (before[..es].ends_with(quotes)
            && before.get(we..).is_some_and(|t| t.starts_with(closes)));
    if plain
        && !marker
        && !quoted
        && typed != '.'
        && (prefix.is_empty() || prefix.ends_with(is_boundary))
    {
        if let Some(r) = sentence_start(prefix, ctx, opts) {
            word = upper_first(&word);
            rule.get_or_insert(r);
        }
    }
    let mut edits = Vec::new();
    if opts.dashes {
        if let Some(e) = dash(before, ts, es, ws, we, &word) {
            if e.start >= ws {
                // "a--b" inside the word.
                word = e.text.clone();
            } else {
                edits.push(e);
            }
            rule.get_or_insert(Rule::Dash);
        }
    }
    let rule = rule?;
    if word != before[es..we] {
        edits.push(TextEdit {
            start: es,
            end: we,
            text: word,
            superscript: false,
        });
    }
    if edits.is_empty() {
        return None;
    }
    Some(Correction {
        rule,
        edits,
        list: None,
        link: None,
        emphasis: None,
    })
}

fn has_inner_dot(w: &str) -> bool {
    let t = w.trim_end_matches('.');
    t.contains('.')
}

/// `Some(rule)` when a word after `prefix` (blank-terminated or empty) starts a sentence.
fn sentence_start(prefix: &str, ctx: Context, opts: &AutoCorrectOptions) -> Option<Rule> {
    let t = prefix.trim_end_matches(is_boundary);
    if t.is_empty() {
        return if ctx.in_table {
            opts.capitalize_cells.then_some(Rule::CapitalizeCell)
        } else {
            opts.capitalize_sentences.then_some(Rule::Capitalize)
        };
    }
    if !opts.capitalize_sentences {
        return None;
    }
    let core = t.trim_end_matches([')', ']', '"', '\'', '”', '’', '»']);
    if core.ends_with("..") || core.ends_with('…') {
        return None;
    }
    if !core.ends_with(['.', '!', '?']) {
        return None;
    }
    if core.ends_with('.') {
        let start = core
            .char_indices()
            .rev()
            .find(|(_, c)| is_boundary(*c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let prev = core[start..].trim_start_matches(is_opener);
        let excepted = opts
            .exceptions
            .iter()
            .any(|x| x == prev || x.to_lowercase() == prev.to_lowercase() && !has_upper(x));
        if excepted {
            return None;
        }
    }
    Some(Rule::Capitalize)
}

/// English day names written in small letters.
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// "tHE" → "The": a small first letter, then only capitals (at least three letters).
fn caps_lock(word: &str) -> Option<String> {
    let cs: Vec<char> = word.chars().collect();
    if cs.len() < 3 || !cs.iter().all(|c| c.is_alphabetic()) {
        return None;
    }
    if !(cs[0].is_lowercase() && cs[1..].iter().all(|c| c.is_uppercase())) {
        return None;
    }
    let mut out: String = cs[0].to_uppercase().collect();
    for c in &cs[1..] {
        out.extend(c.to_lowercase());
    }
    Some(out)
}

/// "THe" → "The" (two capitals, then small letters only).
fn two_caps(word: &str) -> Option<String> {
    let cs: Vec<char> = word.chars().collect();
    if cs.len() < 3 || !cs.iter().all(|c| c.is_alphabetic()) {
        return None;
    }
    if !(cs[0].is_uppercase() && cs[1].is_uppercase() && cs[2..].iter().all(|c| c.is_lowercase())) {
        return None;
    }
    let mut out = String::new();
    out.push(cs[0]);
    out.extend(cs[1].to_lowercase());
    out.extend(&cs[2..]);
    Some(out)
}

/// Opening or closing typographic quote for `typed` after `before`.
fn smart_quote(before: &str, typed: char) -> Correction {
    let prev = before.chars().last();
    let open = prev.is_none_or(|c| {
        is_boundary(c)
            || matches!(
                c,
                '(' | '[' | '{' | '<' | '“' | '‘' | '«' | '-' | '–' | '—' | '/'
            )
    });
    let q = match (typed, open) {
        ('"', true) => '“',
        ('"', false) => '”',
        (_, true) => '‘',
        (_, false) => '’',
    };
    let at = before.len();
    Correction::edit(Rule::SmartQuote, at, at + typed.len_utf8(), q.to_string())
}

/// Dash rules: "word--word" (no blanks) → em dash; "word - word" or "word -- word" → en dash.
fn dash(before: &str, ts: usize, es: usize, ws: usize, we: usize, word: &str) -> Option<TextEdit> {
    if let Some(i) = word.find("--") {
        let l = word[..i].chars().last();
        let r = word[i + 2..].chars().next();
        if l.is_some_and(char::is_alphanumeric)
            && r.is_some_and(char::is_alphanumeric)
            && !word[i + 2..].contains('-')
        {
            let text = format!("{}—{}", &word[..i], &word[i + 2..]);
            return Some(TextEdit {
                start: ws,
                end: we,
                text,
                superscript: false,
            });
        }
    }
    if es < ts {
        return None; // a multi-word replacement covers the dash
    }
    let head = &before[..ts];
    for pat in [" -- ", " - "] {
        if let Some(stem) = head.strip_suffix(pat) {
            if stem
                .chars()
                .last()
                .is_some_and(|c| !is_boundary(c) && c != '-')
            {
                let start = stem.len() + 1;
                return Some(TextEdit {
                    start,
                    end: start + pat.len() - 2,
                    text: "–".into(),
                    superscript: false,
                });
            }
        }
    }
    None
}

/// Unicode vulgar fraction for "1/2" and its kin.
fn fraction(w: &str) -> Option<&'static str> {
    Some(match w {
        "1/2" => "½",
        "1/3" => "⅓",
        "2/3" => "⅔",
        "1/4" => "¼",
        "3/4" => "¾",
        "1/5" => "⅕",
        "1/6" => "⅙",
        "1/8" => "⅛",
        "3/8" => "⅜",
        "5/8" => "⅝",
        "7/8" => "⅞",
        _ => return None,
    })
}

/// Byte where the English ordinal suffix of "21st" starts, when it matches the number.
fn ordinal_suffix(w: &str) -> Option<usize> {
    let split = w.find(|c: char| !c.is_ascii_digit())?;
    if split == 0 || split > 9 {
        return None;
    }
    let n: u64 = w[..split].parse().ok()?;
    let want = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    (w[split..] == *want).then_some(split)
}

/// `*bold*` / `_italic_` ended by a space or punctuation: the markers go, the text between
/// them gets the formatting (ECMA-376 Part 1, §17.3.2.1 b, §17.3.2.16 i). The opening marker
/// starts the paragraph or follows a blank; neither marker touches a blank inside.
fn emphasis(before: &str, typed: char, opts: &AutoCorrectOptions) -> Option<Correction> {
    if !opts.bold_italic || typed == ENTER || !is_delimiter(typed) {
        return None;
    }
    let m = before
        .chars()
        .next_back()
        .filter(|c| *c == '*' || *c == '_')?;
    let close = before.len() - m.len_utf8();
    let inner_end = before[..close].chars().next_back()?;
    if inner_end.is_whitespace() || inner_end == m {
        return None;
    }
    let open = before[..close].rfind(m)?;
    let inner = &before[open + 1..close];
    if inner.is_empty() || inner.starts_with(char::is_whitespace) {
        return None;
    }
    if before[..open]
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace() && !is_opener(c))
    {
        return None;
    }
    Some(Correction {
        rule: Rule::Emphasis,
        edits: vec![
            TextEdit {
                start: open,
                end: open + 1,
                text: String::new(),
                superscript: false,
            },
            TextEdit {
                start: close,
                end: close + m.len_utf8(),
                text: String::new(),
                superscript: false,
            },
        ],
        list: None,
        link: None,
        emphasis: Some((open, close - 1, m == '*')),
    })
}

/// List kind for a marker typed at a paragraph start.
fn list_marker(token: &str) -> Option<AutoList> {
    match token {
        "-" | "*" | "•" => return Some(AutoList::Bullet),
        "1." => return Some(AutoList::Decimal { paren: false }),
        "1)" => return Some(AutoList::Decimal { paren: true }),
        "a." => return Some(AutoList::Letter { paren: false }),
        "a)" => return Some(AutoList::Letter { paren: true }),
        _ => {}
    }
    None
}

/// Hyperlink target of a typed URL or e-mail address.
pub(crate) fn link_target(w: &str) -> Option<String> {
    let lower = w.to_lowercase();
    for scheme in ["http://", "https://", "ftp://", "mailto:"] {
        if lower.starts_with(scheme) && w.len() > scheme.len() {
            return Some(w.to_owned());
        }
    }
    if lower.starts_with("www.") && w.len() > 4 && w[4..].contains('.') {
        return Some(format!("http://{w}"));
    }
    // name@domain.tld
    let (user, host) = w.split_once('@')?;
    let ok_user = !user.is_empty()
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
    let ok_host = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    (ok_user && ok_host).then(|| format!("mailto:{w}"))
}

/// Characters after which AutoFormat Now runs the rules (as if just typed).
const AUTOFORMAT_TRIGGERS: [char; 12] = [
    ' ', '"', '\'', '.', ',', ';', ':', '!', '?', ')', '\t', '\u{201D}',
];

// ------------------------------------------------------------------ session

impl Session {
    /// AutoCorrect after `typed` was typed just before the caret (one undo step of its
    /// own). Returns the rule that changed the text, if any.
    pub fn autocorrect(&mut self, opts: &AutoCorrectOptions, typed: char) -> Result<Option<Rule>> {
        let sel = self.selection;
        if !sel.is_collapsed() || !opts.enabled {
            return Ok(None);
        }
        self.autocorrect_at(opts, sel.focus, typed, true)
    }

    /// Round 27: AutoFormat Now — the reference's AutoFormat rules that AutoCorrect As You
    /// Type knows (smart quotes, ordinals, fractions, dashes, *bold* / _italic_, links, lists)
    /// applied over the whole body, as if every paragraph were typed again; AutoCorrect's
    /// replacement list and capitalisation rules are not part of AutoFormat. Returns the
    /// number of changes.
    pub fn autoformat_document(&mut self, opts: &AutoCorrectOptions) -> Result<usize> {
        let opts = AutoCorrectOptions {
            enabled: true,
            replace_text: false,
            capitalize_sentences: false,
            capitalize_cells: false,
            two_initial_caps: false,
            capitalize_days: false,
            caps_lock: false,
            ..opts.clone()
        };
        let keep = self.selection;
        let mut changes = 0;
        let mut id = 0;
        while id < self.paragraph_count() {
            let mut from = 0usize;
            while let Some(text) = self.para_text(id) {
                let Some((at, ch)) = text
                    .get(from..)
                    .and_then(|rest| {
                        rest.char_indices()
                            .find(|(_, c)| AUTOFORMAT_TRIGGERS.contains(c))
                    })
                    .map(|(k, c)| (from + k, c))
                else {
                    break;
                };
                let end = at + ch.len_utf8();
                let len = text.len();
                if self
                    .autocorrect_at(&opts, Pos::new(id, end), ch, false)?
                    .is_some()
                {
                    changes += 1;
                }
                // Continue after the trigger, where it is now.
                let now = self.para_text(id).map_or(0, |t| t.len());
                let mut next = (end + now).saturating_sub(len);
                let t = self.para_text(id).unwrap_or_default();
                while next < t.len() && !t.is_char_boundary(next) {
                    next += 1;
                }
                if next <= from && now >= len {
                    next = end;
                }
                from = next.min(t.len());
                if from >= t.len() {
                    break;
                }
            }
            // The paragraph's end (lists and links made at Enter).
            let n = self.paragraph_count();
            let len = self.para_text(id).map_or(0, |t| t.len());
            if self
                .autocorrect_at(&opts, Pos::new(id, len), ENTER, false)?
                .is_some()
            {
                changes += 1;
            }
            id += 1 + self.paragraph_count().saturating_sub(n);
        }
        if keep.focus.para < self.paragraph_count() {
            let clamp = |p: Pos, s: &Self| {
                let l = s.para_text(p.para).map_or(0, |t| t.len());
                Pos::new(p.para, p.offset.min(l))
            };
            self.selection = Selection {
                anchor: clamp(keep.anchor, self),
                focus: clamp(keep.focus, self),
            };
        }
        Ok(changes)
    }

    /// AutoCorrect the end of the paragraph before the caret after Enter split it.
    pub fn autocorrect_break(&mut self, opts: &AutoCorrectOptions) -> Result<Option<Rule>> {
        let sel = self.selection;
        if !sel.is_collapsed() || sel.focus.offset != 0 || sel.focus.para == 0 || !opts.enabled {
            return Ok(None);
        }
        let id = sel.focus.para - 1;
        let len = self.para_text(id).map_or(0, |t| t.len());
        self.autocorrect_at(opts, Pos::new(id, len), ENTER, false)
    }

    fn autocorrect_at(
        &mut self,
        opts: &AutoCorrectOptions,
        at: Pos,
        typed: char,
        move_caret: bool,
    ) -> Result<Option<Rule>> {
        let Some(path) = bo_model::index::para_path(&self.doc, at.para) else {
            return Ok(None);
        };
        let path = &path;
        let p = para_clone(&self.doc, path)?;
        let text = bo_model::index::para_index_text(&p);
        let ctx = Context {
            in_table: path.len() > 2,
            list: p.props.num.is_some_and(|n| n.num_id != 0),
        };
        let Some(c) = correct(&text, at.offset, typed, &ctx, opts) else {
            return Ok(None);
        };
        // A link over text that already is one changes nothing.
        if let Some((s, e, _)) = &c.link {
            let atoms = para::slice(&para::flatten(&p), *s, *e);
            if !atoms.is_empty() && atoms.iter().all(|(r, _)| r.link.is_some()) {
                return Ok(None);
            }
        }
        let rule = c.rule;
        self.edit(|tx, sel| {
            let caret = apply(tx, at, &c)?;
            Ok(if move_caret {
                Selection::caret(Pos::new(at.para, caret))
            } else {
                sel
            })
        })?;
        Ok(Some(rule))
    }
}

/// Apply `c` to paragraph `at.para`; returns the new byte offset of `at`.
fn apply(tx: &mut Tx<'_>, at: Pos, c: &Correction) -> Result<usize> {
    let path = crate::path_by_id(tx.doc, at.para)?;
    let mut p = para_clone(tx.doc, &path)?;
    let mut atoms = para::flatten(&p);
    let len_before = para::len(&atoms);
    let tail = len_before.saturating_sub(at.offset);
    let mut edits = c.edits.clone();
    edits.sort_by_key(|e| std::cmp::Reverse(e.start));
    for e in &edits {
        let mut props = para::props_at(&atoms, if e.end > e.start { e.end } else { e.start });
        if e.superscript {
            props.vert_align = Some(VertAlign::Superscript);
        }
        replace_range(tx, &mut atoms, e.start, e.end, &e.text, &props);
    }
    if let Some((s, e, target)) = &c.link {
        let a = para::split_at(&mut atoms, *s);
        let b = para::split_at(&mut atoms, *e);
        for (r, _) in &mut atoms[a..b] {
            link_props(r, target);
        }
    }
    if let Some((s, e, bold)) = c.emphasis {
        let a = para::split_at(&mut atoms, s);
        let b = para::split_at(&mut atoms, e);
        for (r, _) in &mut atoms[a..b] {
            if bold {
                r.bold = Some(true);
            } else {
                r.italic = Some(true);
            }
        }
    }
    if let Some((kind, end)) = c.list {
        let props = para::props_at(&atoms, end);
        replace_range(tx, &mut atoms, 0, end, "", &props);
        let old = tx.doc.numbering.clone();
        let mut new = old.clone();
        let id = add_list(&mut new, kind);
        tx.push(Op::Numbering {
            old: Box::new(old),
            new: Box::new(new),
        })?;
        p.props.num = Some(NumRef {
            num_id: id,
            ilvl: 0,
        });
    }
    let caret = para::len(&atoms).saturating_sub(tail);
    tx.replace_para(&path, para::with_atoms(&p, atoms))?;
    Ok(caret)
}

/// Replace `start..end` with `text` (tracked as a deletion + insertion in track changes).
fn replace_range(
    tx: &mut Tx<'_>,
    atoms: &mut Vec<para::Atom>,
    start: usize,
    end: usize,
    text: &str,
    props: &RunProps,
) {
    let at = if let Some(tr) = tx.track.as_mut() {
        let mark = tr.mark();
        let removed = revisions::mark_deleted(atoms, start, end, tr, &mark);
        end - removed
    } else {
        para::delete(atoms, start, end);
        start
    };
    if !text.is_empty() {
        let new = tx.mark_replacing(atoms, at, para::text_atoms(text, props), props.ins.as_ref());
        para::insert(atoms, at, new);
    }
}

impl Session {
    /// Insert / edit a hyperlink (ECMA-376 Part 1, §17.16.22 hyperlink) at the selection, the
    /// way the Insert Link dialog does: the selected text (within its first paragraph) becomes
    /// the link, showing `display` when that differs from it; with nothing selected `display`
    /// (or the address) is typed as the link. An empty `target` removes the links of the
    /// selection. The caret goes after the link; one undo step.
    pub fn set_link(&mut self, target: &str, display: &str) -> Result<Selection> {
        self.set_link_with(&crate::link::LinkSpec {
            target: target.to_owned(),
            display: display.to_owned(),
            ..crate::link::LinkSpec::default()
        })
    }

    /// [`Self::set_link`] with a screen tip and a target frame, or to a heading, which gets a
    /// bookmark when it has none.
    pub fn set_link_with(&mut self, spec: &crate::link::LinkSpec) -> Result<Selection> {
        let (target, display) = (spec.target.as_str(), spec.display.as_str());
        let extra = bo_model::LinkExtra::new(spec.tip.clone(), spec.frame.clone());
        if let Some(sel) = self.selected_object() {
            return self.set_object_link(sel, spec, extra);
        }
        let heading = spec.heading;
        let name = spec.name.clone().filter(|n| !n.trim().is_empty());
        let target = target.trim().to_owned();
        let display = display.to_owned();
        self.edit(move |tx, sel| {
            let target = match heading {
                Some(h) => format!("#{}", tx.bookmark_paragraph(h)?),
                None => target,
            };
            let (a, b) = sel.ordered();
            let paths = tx.paths();
            let path = path_of(tx.doc, &paths, a.para)?;
            let p = para_clone(tx.doc, &path)?;
            let mut atoms = para::flatten(&p);
            let len = para::len(&atoms);
            let end = if a.para == b.para {
                b.offset.min(len)
            } else {
                len
            };
            let text = bo_model::index::para_index_text(&p);
            let current = text.get(a.offset..end).unwrap_or_default();
            let display = match (display.is_empty(), current.is_empty()) {
                (true, true) => name.clone().unwrap_or_else(|| target.clone()),
                (true, false) => current.to_owned(),
                _ => display.clone(),
            };
            if target.is_empty() {
                // Nothing selected: the whole link at the caret.
                let (from, to) = if a.offset == end {
                    link_span(&atoms, a.offset).unwrap_or((a.offset, end))
                } else {
                    (a.offset, end)
                };
                let i = para::split_at(&mut atoms, from);
                let j = para::split_at(&mut atoms, to);
                for (r, _) in &mut atoms[i..j] {
                    r.link_extra = None;
                    if r.link.take().is_some() {
                        r.color = None;
                        r.theme_color = None;
                        r.underline = None;
                    }
                }
                tx.replace_para(&path, para::with_atoms(&p, atoms))?;
                return Ok(sel);
            }
            let (s, e) = if current.is_empty() || current != display {
                let mut props = para::props_at(&atoms, a.offset);
                link_props(&mut props, &target);
                props.link_extra.clone_from(&extra);
                let before = para::len(&atoms);
                replace_range(tx, &mut atoms, a.offset, end, &display, &props);
                // Tracked: the replaced text stays (deleted) before the new text.
                let kept = para::len(&atoms) + (end - a.offset) - before - display.len();
                let s = a.offset + kept;
                (s, s + display.len())
            } else {
                (a.offset, end)
            };
            let i = para::split_at(&mut atoms, s);
            let j = para::split_at(&mut atoms, e);
            for (r, _) in &mut atoms[i..j] {
                link_props(r, &target);
                r.link_extra.clone_from(&extra);
            }
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(Selection::caret(Pos::new(a.para, e)))
        })
    }

    /// Target of the hyperlink at the caret (or at the start of the selection).
    pub fn link_at_selection(&self) -> Option<String> {
        let (a, _) = self.selection().ordered();
        if let Some(l) = self.object_link() {
            return Some(l.target.clone());
        }
        let p = bo_model::index::para_by_id(self.doc(), a.para)?;
        let atoms = para::flatten(p);
        let probe = |o: usize| para::props_at(&atoms, o).link;
        probe(a.offset + 1)
            .filter(|_| a.offset < para::len(&atoms))
            .or_else(|| probe(a.offset))
    }
}

/// Byte range of the hyperlink around `at` (the atoms before and after it with the same target).
fn link_span(atoms: &[para::Atom], at: usize) -> Option<(usize, usize)> {
    let mut pos = 0;
    let spans: Vec<(usize, usize, Option<&String>)> = atoms
        .iter()
        .map(|(r, c)| {
            let s = pos;
            pos += para::atom_len(c);
            (s, pos, r.link.as_ref())
        })
        .collect();
    let i = spans
        .iter()
        .position(|&(s, e, l)| l.is_some() && s <= at && at <= e && s < e)?;
    let target = spans[i].2;
    let mut from = i;
    while from > 0 && spans[from - 1].2 == target {
        from -= 1;
    }
    let mut to = i;
    while to + 1 < spans.len() && spans[to + 1].2 == target {
        to += 1;
    }
    Some((spans[from].0, spans[to].1))
}

/// Hyperlink look: §17.3.2.6 color and §17.3.2.40 u single.
pub(crate) fn link_props(r: &mut RunProps, target: &str) {
    r.link = Some(target.to_owned());
    r.color = Color::from_hex("0563C1");
    r.underline = Some(Underline::Single);
}

/// Add a one-level-style list definition for `kind` (§17.9.6 lvl); returns its `numId`.
fn add_list(n: &mut bo_model::Numbering, kind: AutoList) -> i32 {
    let id = n.add_simple_list(matches!(kind, AutoList::Bullet));
    let suffix = |paren: bool| if paren { ")" } else { "." };
    let abs = n.nums.iter().find(|x| x.id == id).map(|x| x.abstract_id);
    if let Some(a) = n.abstracts.iter_mut().find(|a| Some(a.id) == abs) {
        if let Some(l0) = a.levels.first_mut() {
            match kind {
                AutoList::Bullet => {}
                AutoList::Decimal { paren } => {
                    l0.format = NumFormat::Decimal;
                    l0.text = format!("%1{}", suffix(paren));
                }
                AutoList::Letter { paren } => {
                    l0.format = NumFormat::LowerLetter;
                    l0.text = format!("%1{}", suffix(paren));
                }
            }
        }
    }
    id
}

#[cfg(test)]
mod tests;
