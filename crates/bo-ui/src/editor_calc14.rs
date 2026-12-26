//! Comment › Accounting Calculator (round 14): an adding machine with a paper tape, its layout
//! and arithmetic observed on the reference editor with posted clicks.
//!
//! A number followed by + or − goes on the tape. × and ÷ wait for the next number and work on
//! the one before. = closes the calculation with a Total row, ST prints a Subtotal and goes on,
//! GT adds up the totals. n % takes that part of the running total and waits for + or −. Amounts
//! and comments of the tape can be changed, the totals follow. Every key can be undone; To PDF
//! puts the tape on the page as a comment.
use crate::editor_window::{inside, Estimate};
use crate::popup::{Choice, MenuItem};
use crate::reader_window::rounded;
use crate::{EditorWindow, Input, Key, Painter, TextMeasure, TextStyle};
use bo_render::{PathSeg, Rgba};

#[path = "editor_calc31.rs"]
mod access31;

const BG: Rgba = Rgba(250, 250, 250, 255);
const TITLE: Rgba = Rgba(235, 240, 248, 255);
const LINE: Rgba = Rgba(209, 209, 209, 255);
const KEY: Rgba = Rgba(243, 243, 243, 255);
const HOVER: Rgba = Rgba(229, 229, 229, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const INK: Rgba = Rgba(26, 26, 26, 255);
const GREY: Rgba = Rgba(160, 160, 160, 255);
const RED: Rgba = Rgba(224, 30, 30, 255);
const BLUE: Rgba = Rgba(0, 120, 190, 255);
/// Window size and the first tape row, 125 % px.
const SIZE: (f32, f32) = (954.0, 477.0);
const TAPE_TOP: f32 = 217.0;
const TAPE_BOTTOM: f32 = 430.0;
const ROW: f32 = 21.0;
/// Rows that fit.
const FIT: usize = ((TAPE_BOTTOM - TAPE_TOP) / ROW) as usize;

/// Keys: action, box (125 % px in the window).
const KEYS: [(&str, [f32; 4]); 29] = [
    ("back", [18.0, 189.0, 92.0, 38.0]),
    ("MR", [135.0, 189.0, 40.0, 38.0]),
    ("MC", [188.0, 189.0, 40.0, 38.0]),
    ("MS", [240.0, 189.0, 40.0, 38.0]),
    ("M+", [307.0, 189.0, 40.0, 38.0]),
    ("M-", [359.0, 189.0, 40.0, 38.0]),
    ("*", [18.0, 240.0, 40.0, 38.0]),
    ("+/-", [70.0, 240.0, 40.0, 38.0]),
    ("7", [135.0, 240.0, 40.0, 38.0]),
    ("8", [188.0, 240.0, 40.0, 38.0]),
    ("9", [240.0, 240.0, 40.0, 38.0]),
    ("-", [307.0, 240.0, 40.0, 38.0]),
    ("GT", [359.0, 240.0, 40.0, 38.0]),
    ("/", [18.0, 291.0, 40.0, 38.0]),
    ("%", [70.0, 291.0, 40.0, 38.0]),
    ("4", [135.0, 291.0, 40.0, 38.0]),
    ("5", [188.0, 291.0, 40.0, 38.0]),
    ("6", [240.0, 291.0, 40.0, 38.0]),
    ("ST", [359.0, 291.0, 40.0, 38.0]),
    ("C", [18.0, 342.0, 40.0, 38.0]),
    ("sqrt", [70.0, 342.0, 40.0, 38.0]),
    ("1", [135.0, 342.0, 40.0, 38.0]),
    ("2", [188.0, 342.0, 40.0, 38.0]),
    ("3", [240.0, 342.0, 40.0, 38.0]),
    ("+", [307.0, 291.0, 40.0, 140.0]),
    ("=", [359.0, 342.0, 40.0, 89.0]),
    ("CE", [18.0, 393.0, 40.0, 38.0]),
    ("1/x", [70.0, 393.0, 40.0, 38.0]),
    ("0", [135.0, 393.0, 40.0, 38.0]),
];
const KEYS_LAST: [(&str, [f32; 4]); 2] = [
    ("00", [188.0, 393.0, 40.0, 38.0]),
    (".", [240.0, 393.0, 40.0, 38.0]),
];

/// Toolbar: action, label key, centre x (125 % px), whether it opens a menu.
const TOOLS: [(&str, &str, f32, bool); 9] = [
    ("reset", "pdfCalc14.reset", 57.0, false),
    ("undo", "pdfRound18.undo", 142.0, false),
    ("redo", "pdfRound18.redo", 220.0, false),
    ("date", "pdfCalc14.dateTime", 307.0, true),
    ("addLine", "pdfCalc14.addLine", 386.0, false),
    ("delLine", "pdfCalc14.delLine", 466.0, false),
    ("clear", "pdfCalc14.clearTape", 555.0, false),
    ("decimals", "pdfCalc14.decimal", 644.0, true),
    ("rounding", "pdfCalc14.rounding", 724.0, true),
];

/// How results are cut to the shown decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Rounding {
    Up,
    #[default]
    Half,
    Down,
}

/// A row of the tape.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Line {
    pub comment: String,
    pub amount: f64,
    /// `+ - * /`, `+/-` (a percentage waiting for its sign), `S`, `=`, `G`.
    pub op: &'static str,
    /// A percentage of the running total: the amount follows it.
    percent: Option<f64>,
}

impl Line {
    /// A number the user gave (totals follow from the other rows).
    fn number(&self) -> bool {
        !matches!(self.op, "S" | "=" | "G")
    }
}

/// What undo brings back.
#[derive(Debug, Clone, PartialEq, Default)]
struct State {
    tape: Vec<Line>,
    entry: String,
    /// The number shown when nothing is being typed.
    shown: f64,
    /// `shown` can start the next step (a total, a recalled number …).
    fresh: bool,
    /// × or ÷ waiting for its second number.
    pending: Option<&'static str>,
    memory: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Keys,
    Name,
    Comment(usize),
    Amount(usize),
}

/// Decimals value of "F (float)".
const FLOAT: usize = 99;

/// The calculator.
#[derive(Debug)]
pub(crate) struct Calc {
    now: State,
    undo: Vec<State>,
    redo: Vec<State>,
    pub(crate) decimals: usize,
    pub(crate) rounding: Rounding,
    /// The tape on the page ends with the date and time.
    show_time: bool,
    name: String,
    selected: Option<usize>,
    focus: Focus,
    /// Digits typed into an amount of the tape.
    edit: String,
    /// Window position (device px), drag offset, tape scroll in rows.
    at: Option<[f32; 2]>,
    drag: Option<[f32; 2]>,
    scroll: usize,
    hover: Option<&'static str>,
}

impl Default for Calc {
    fn default() -> Self {
        Self {
            now: State::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            decimals: 2,
            rounding: Rounding::Half,
            show_time: true,
            name: String::new(),
            selected: None,
            focus: Focus::Keys,
            edit: String::new(),
            at: None,
            drag: None,
            scroll: 0,
            hover: None,
        }
    }
}

impl Calc {
    fn round(&self, v: f64, decimals: usize) -> f64 {
        let k = 10_f64.powi(decimals as i32);
        // A hair of tolerance: 0.1 + 0.2 must not round up.
        let x = v * k;
        let near = x.round();
        let x = if (x - near).abs() < 1e-6 { near } else { x };
        let r = match self.rounding {
            Rounding::Half => x.abs().round() * x.signum(),
            Rounding::Up => x.abs().ceil() * x.signum(),
            Rounding::Down => x.trunc(),
        };
        if r == 0.0 {
            0.0
        } else {
            r / k
        }
    }

    pub(crate) fn text(&self, v: f64) -> String {
        self.text_with(v, 0)
    }

    /// `v` with `more` extra decimals (percentages show two more).
    fn text_with(&self, v: f64, more: usize) -> String {
        if !v.is_finite() {
            return "Error".into();
        }
        if self.decimals == FLOAT {
            let s = format!("{v:.10}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            return if s == "-0" { "0".into() } else { s.to_owned() };
        }
        let d = self.decimals + more;
        format!("{:.d$}", self.round(v, d))
    }

    /// The amount of a tape row as shown.
    fn amount(&self, l: &Line) -> String {
        self.text_with(l.amount, if l.percent.is_some() { 2 } else { 0 })
    }

    /// The display's text.
    pub(crate) fn display(&self) -> String {
        if self.now.entry.is_empty() {
            self.text(self.now.shown)
        } else {
            self.now.entry.clone()
        }
    }

    fn keep(&mut self) {
        if self.undo.len() == 200 {
            self.undo.remove(0);
        }
        self.undo.push(self.now.clone());
        self.redo.clear();
    }

    fn value(&self) -> f64 {
        self.now.entry.parse().unwrap_or(self.now.shown)
    }

    fn line(&mut self, comment: &str, amount: f64, op: &'static str) {
        self.now.tape.push(Line {
            comment: comment.to_owned(),
            amount,
            op,
            percent: None,
        });
        self.recompute();
    }

    /// Totals, subtotals and percentages follow the numbers above them. × and ÷ work on the
    /// number just before them (2 + 3 × 4 = 14, as on the reference).
    fn recompute(&mut self) {
        let (mut sum, mut term, mut grand) = (0.0, 0.0, 0.0);
        for l in &mut self.now.tape {
            if let Some(p) = l.percent {
                l.amount = (sum + term) * p / 100.0;
            }
            match l.op {
                "*" => term *= l.amount,
                "/" => term /= l.amount,
                "S" => l.amount = sum + term,
                "=" => {
                    l.amount = sum + term;
                    grand += l.amount;
                    (sum, term) = (0.0, 0.0);
                }
                "G" => l.amount = grand,
                "+/-" => {}
                o => {
                    sum += term;
                    term = if o == "-" { -l.amount } else { l.amount };
                }
            }
        }
    }

    /// Rows of the calculation going on.
    fn open_rows(&self) -> usize {
        self.now
            .tape
            .iter()
            .rev()
            .take_while(|l| !matches!(l.op, "=" | "G"))
            .count()
    }

    fn percent_waits(&self) -> bool {
        self.now.tape.last().is_some_and(|l| l.op == "+/-")
    }

    /// Put the number in hand on the tape with `op` (`+`, `-`) or finish × ÷.
    fn step(&mut self, op: &'static str) {
        if self.percent_waits() {
            // The waiting percentage takes this sign.
            if let Some(l) = self.now.tape.last_mut() {
                l.op = op;
            }
            self.recompute();
            self.now.fresh = false;
            return;
        }
        if self.now.entry.is_empty() && !self.now.fresh {
            return;
        }
        let v = self.value();
        let op = self.now.pending.take().unwrap_or(op);
        self.line("", v, op);
        self.now.shown = v;
        self.now.entry.clear();
        self.now.fresh = false;
    }

    /// Print a total row and show it.
    fn total(&mut self, label: &str, op: &'static str) {
        self.line(label, 0.0, op);
        self.now.shown = self.now.tape.last().map_or(0.0, |l| l.amount);
        self.now.entry.clear();
        self.now.pending = None;
        self.now.fresh = op != "S";
    }

    /// Press a key of the machine.
    pub(crate) fn press(&mut self, key: &str, words: &Words) {
        let back = match key {
            "undo" => self.undo.pop(),
            "redo" => self.redo.pop(),
            _ => None,
        };
        if key == "undo" || key == "redo" {
            if let Some(s) = back {
                let old = std::mem::replace(&mut self.now, s);
                if key == "undo" {
                    self.redo.push(old);
                } else {
                    self.undo.push(old);
                }
            }
            self.selected = None;
            self.scroll = self.max_scroll();
            return;
        }
        self.keep();
        match key {
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "00" | "." => {
                type_digit(&mut self.now.entry, key);
            }
            "back" => {
                self.now.entry.pop();
                if self.now.entry.is_empty() {
                    self.now.shown = 0.0;
                    self.now.fresh = false;
                }
            }
            "+" => self.step("+"),
            "-" => self.step("-"),
            "*" | "/" => {
                self.step("+");
                if self.open_rows() > 0 {
                    self.now.pending = Some(if key == "*" { "*" } else { "/" });
                }
            }
            // A waiting percentage needs its sign first.
            "=" if !self.percent_waits() => {
                self.step("+");
                if self.open_rows() > 0 {
                    self.total(&words.total, "=");
                }
            }
            "ST" if !self.percent_waits() => {
                self.step("+");
                if self.open_rows() > 0 {
                    self.total(&words.subtotal, "S");
                }
            }
            "GT" if self.open_rows() == 0 && !self.now.tape.is_empty() => {
                self.total(&words.grand, "G");
            }
            "%" => {
                if self.open_rows() > 0 && !self.now.entry.is_empty() && self.now.pending.is_none()
                {
                    let p = self.value();
                    let label = format!("{} %", self.text(p));
                    self.now.tape.push(Line {
                        comment: label,
                        amount: 0.0,
                        op: "+/-",
                        percent: Some(p),
                    });
                    self.recompute();
                    self.now.entry.clear();
                    self.now.shown = self.now.tape.last().map_or(0.0, |l| l.amount);
                } else {
                    self.set(self.value() / 100.0);
                }
            }
            "+/-" => self.set(-self.value()),
            "sqrt" => self.set(self.value().sqrt()),
            "1/x" => self.set(1.0 / self.value()),
            "CE" => {
                self.now.entry.clear();
                self.now.shown = 0.0;
                self.now.fresh = false;
            }
            "C" => {
                let keep = self.now.tape.len() - self.open_rows();
                self.now.tape.truncate(keep);
                self.now.entry.clear();
                self.now.shown = 0.0;
                self.now.fresh = false;
                self.now.pending = None;
            }
            "MS" => self.now.memory = self.value(),
            "M+" => self.now.memory += self.value(),
            "M-" => self.now.memory -= self.value(),
            "MC" => self.now.memory = 0.0,
            "MR" => self.set(self.now.memory),
            "addLine" => {
                // After the selected row, else at the end; its amount is typed into the tape.
                let end = self.now.tape.len();
                let at = self.selected.map_or(end, |i| i + 1).min(end);
                self.now.tape.insert(
                    at,
                    Line {
                        op: "+",
                        ..Line::default()
                    },
                );
                self.recompute();
                self.selected = Some(at);
                self.focus = Focus::Amount(at);
                self.edit.clear();
                self.scroll = self.scroll.max((at + 1).saturating_sub(FIT));
                return;
            }
            "delLine" => {
                if let Some(i) = self.selected.filter(|&i| i < self.now.tape.len()) {
                    self.now.tape.remove(i);
                    self.recompute();
                    self.selected = None;
                    self.focus = Focus::Keys;
                    self.scroll = self.scroll.min(self.max_scroll());
                }
                return;
            }
            "clear" => {
                self.now.tape.clear();
                self.now.pending = None;
                self.selected = None;
            }
            "reset" => {
                self.now = State::default();
                self.decimals = 2;
                self.rounding = Rounding::Half;
                self.show_time = true;
                self.name.clear();
                self.selected = None;
            }
            _ => {}
        }
        self.scroll = self.max_scroll();
    }

    /// Replace the number in hand.
    fn set(&mut self, v: f64) {
        self.now.entry.clear();
        self.now.shown = if v.is_finite() { v } else { f64::NAN };
        self.now.fresh = v.is_finite();
    }

    /// Type into the tape: a comment or a number's amount.
    fn type_tape(&mut self, text: &str) {
        self.keep();
        match self.focus {
            Focus::Comment(i) => {
                if let Some(l) = self.now.tape.get_mut(i) {
                    l.comment.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            Focus::Amount(i) => {
                for c in text.chars() {
                    let mut b = [0; 4];
                    let c = if c == ',' { '.' } else { c };
                    if c.is_ascii_digit() || c == '.' {
                        type_digit(&mut self.edit, c.encode_utf8(&mut b));
                    }
                }
                self.set_amount(i);
            }
            _ => {}
        }
    }

    fn set_amount(&mut self, i: usize) {
        let v = self.edit.parse().unwrap_or(0.0);
        if let Some(l) = self.now.tape.get_mut(i).filter(|l| l.number()) {
            l.amount = v;
            l.percent = None;
        }
        self.recompute();
    }

    fn back_tape(&mut self) {
        self.keep();
        match self.focus {
            Focus::Comment(i) => {
                if let Some(l) = self.now.tape.get_mut(i) {
                    l.comment.pop();
                }
            }
            Focus::Amount(i) => {
                self.edit.pop();
                self.set_amount(i);
            }
            _ => {}
        }
    }

    fn can(&self, key: &str) -> bool {
        match key {
            "undo" => !self.undo.is_empty(),
            "redo" => !self.redo.is_empty(),
            "delLine" => self.selected.is_some(),
            "pdf" => !self.now.tape.is_empty(),
            _ => true,
        }
    }

    fn max_scroll(&self) -> usize {
        self.now.tape.len().saturating_sub(FIT)
    }

    /// Row numbers (they start again after a total) and inks (red: taken away; blue: counted
    /// in a subtotal).
    fn marks(&self) -> Vec<(Option<usize>, Rgba)> {
        let tape = &self.now.tape;
        let mut n = 0;
        tape.iter()
            .enumerate()
            .map(|(i, l)| {
                let sub = l.op != "S"
                    && tape[i..]
                        .iter()
                        .take_while(|l| !matches!(l.op, "=" | "G"))
                        .any(|l| l.op == "S");
                let ink = match l.op {
                    "-" => RED,
                    _ if sub => BLUE,
                    _ => INK,
                };
                if matches!(l.op, "=" | "G") {
                    n = 0;
                    return (None, ink);
                }
                n += 1;
                (Some(n), ink)
            })
            .collect()
    }

    /// The rows for the page.
    fn page_rows(&self) -> Vec<bo_pdfread::TapeLine> {
        self.now
            .tape
            .iter()
            .zip(self.marks())
            .map(|(l, (n, ink))| bo_pdfread::TapeLine {
                number: n.map_or_else(String::new, |n| n.to_string()),
                text: l.comment.clone(),
                amount: self.amount(l),
                op: l.op.to_owned(),
                color: [ink.0, ink.1, ink.2],
            })
            .collect()
    }

    fn origin(&self, size: (f32, f32), k: f32) -> [f32; 2] {
        let [x, y] = self.at.unwrap_or([
            ((size.0 - SIZE.0 * k) / 2.0).round(),
            ((size.1 - SIZE.1 * k) / 2.0).round(),
        ]);
        [
            x.clamp(0.0, (size.0 - SIZE.0 * k).max(0.0)),
            y.clamp(0.0, (size.1 - 40.0 * k).max(0.0)),
        ]
    }
}

/// Add a digit key (`0`–`9`, `00`, `.`) to a typed number.
fn type_digit(e: &mut String, key: &str) {
    if e.len() >= 15 || (key == "." && e.contains('.')) {
        return;
    }
    if e.is_empty() && key == "." {
        e.push('0');
    }
    if e == "0" && key != "." {
        e.clear();
    }
    e.push_str(if e.is_empty() && key == "00" {
        "0"
    } else {
        key
    });
}

/// Localised labels of the total rows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Words {
    pub total: String,
    pub subtotal: String,
    pub grand: String,
}

fn keys() -> impl Iterator<Item = (&'static str, [f32; 4])> {
    KEYS.iter().chain(&KEYS_LAST).copied()
}

/// Action under a point of the window (125 % px).
fn action_at(x: f32, y: f32) -> Option<&'static str> {
    if inside([904.0, 0.0, 50.0, 31.0], x, y) {
        return Some("close");
    }
    if inside([774.0, 45.0, 162.0, 45.0], x, y) {
        return Some("pdf");
    }
    keys()
        .find(|(_, r)| inside(*r, x, y))
        .map(|k| k.0)
        .or_else(|| {
            TOOLS
                .iter()
                .find(|t| inside([t.2 - 36.0, 34.0, 72.0, 76.0], x, y))
                .map(|t| t.0)
        })
}

impl EditorWindow {
    fn calc_words14(&self) -> Words {
        Words {
            total: self.t("pdfCalc14.total"),
            subtotal: self.t("pdfCalc14.subtotal"),
            grand: self.t("pdfCalc14.grandTotal"),
        }
    }

    /// Open the calculator, or close it when it is open.
    pub(crate) fn open_calc14(&mut self) {
        self.calc14 = match self.calc14.take() {
            Some(_) => None,
            None => Some(Calc::default()),
        };
    }

    /// A choice of the Decimal and Rounding menus.
    pub(crate) fn calc14_command(&mut self, cmd: &str) -> bool {
        let Some(rest) = cmd.strip_prefix("calc14.") else {
            return false;
        };
        if let Some(c) = self.calc14.as_mut() {
            match rest {
                "up" => c.rounding = Rounding::Up,
                "half" => c.rounding = Rounding::Half,
                "down" => c.rounding = Rounding::Down,
                "time" => c.show_time = true,
                "noTime" => c.show_time = false,
                "float" => c.decimals = FLOAT,
                n => c.decimals = n.parse().unwrap_or(2).min(6),
            }
        }
        true
    }

    fn calc14_run(&mut self, act: &'static str, at: [f32; 4]) {
        let words = self.calc_words14();
        let Some(c) = self.calc14.as_ref() else {
            return;
        };
        if !c.can(act) {
            return;
        }
        let item = |label: String, cmd: String, checked: bool| MenuItem {
            label,
            choice: Choice::Command(cmd),
            checked,
            dim: false,
        };
        match act {
            "close" => self.calc14 = None,
            "decimals" => {
                let now = c.decimals;
                let mut items: Vec<MenuItem> = (0..=6)
                    .map(|n| item(n.to_string(), format!("calc14.{n}"), n == now))
                    .collect();
                let float = self.t("pdfCalc14.float");
                items.push(item(float, "calc14.float".into(), now == FLOAT));
                self.r.menu_at(items, at, "calc14");
            }
            "date" => {
                let on = c.show_time;
                let items = vec![
                    item(self.t("pdfCalc14.showTime"), "calc14.time".into(), on),
                    item(self.t("pdfCalc14.hideTime"), "calc14.noTime".into(), !on),
                ];
                self.r.menu_at(items, at, "calc14");
            }
            "rounding" => {
                let now = c.rounding;
                let items = [
                    ("pdfCalc14.roundUp", "up", Rounding::Up),
                    ("pdfCalc14.roundHalf", "half", Rounding::Half),
                    ("pdfCalc14.roundDown", "down", Rounding::Down),
                ]
                .into_iter()
                .map(|(k, v, r)| item(self.t(k), format!("calc14.{v}"), now == r))
                .collect();
                self.r.menu_at(items, at, "calc14");
            }
            "pdf" => {
                let (rows, title) = (c.page_rows(), c.name.trim().to_owned());
                let foot = if c.show_time {
                    crate::reader_window::panels8::local_now()
                } else {
                    String::new()
                };
                self.tape_to_page14(&title, &rows, &foot);
            }
            _ => {
                if let Some(c) = self.calc14.as_mut() {
                    c.focus = Focus::Keys;
                    c.press(act, &words);
                }
            }
        }
    }

    /// The tape as a comment: its left edge and middle at the centre of the view, as on the
    /// reference.
    fn tape_to_page14(&mut self, title: &str, rows: &[bo_pdfread::TapeLine], foot: &str) {
        let d = self.r.doc_area();
        let (x, y) = (d[0] + d[2] / 2.0, d[1] + d[3] / 2.0);
        let spot = self.view().and_then(|v| {
            // Between two pages: the first one shown.
            v.window_to_doc(x, y)
                .or_else(|| Some((*v.visible_pages().first()?, 200.0, 300.0)))
        });
        let Some((page, px, py)) = spot else {
            let s = self.t("pdfCalc14.needDocument");
            self.set_status(&s);
            return;
        };
        let author = self.prefs.author.clone();
        match self.doc_edit(|d| d.add_tape(page, (px, py), title, rows, foot, &author)) {
            Ok(_) => {
                if let Some(v) = self.r.view_mut() {
                    v.invalidate_page(page);
                }
                self.after_doc_edit();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Input of the calculator; true when used. Clicks outside it go to the document, and an
    /// open menu comes first.
    pub(crate) fn calc14_input(&mut self, input: &Input) -> bool {
        if self.calc14.is_none() || self.r.modal_open() {
            return false;
        }
        let (size, k) = (self.r.window_size(), self.r.ui_scale() / 1.25);
        let words = self.calc_words14();
        let Some(c) = self.calc14.as_mut() else {
            return false;
        };
        let [ox, oy] = c.origin(size, k);
        let on = |x: f32, y: f32| inside([ox, oy, SIZE.0 * k, SIZE.1 * k], x, y);
        match *input {
            Input::Move { x, y } => {
                let h = action_at((x - ox) / k, (y - oy) / k);
                let changed = h != c.hover;
                c.hover = h;
                on(x, y) || changed
            }
            Input::Press { x, y, .. } if on(x, y) => {
                let (lx, ly) = ((x - ox) / k, (y - oy) / k);
                if let Some(a) = action_at(lx, ly) {
                    self.calc14_run(a, [x, y, 0.0, 0.0]);
                    return true;
                }
                c.focus = Focus::Keys;
                c.selected = None;
                if ly < 31.0 {
                    c.drag = Some([x - ox, y - oy]);
                } else if inside([435.0, 126.0, 501.0, 51.0], lx, ly) {
                    c.focus = Focus::Name;
                } else if lx > 435.0 && (TAPE_TOP..TAPE_BOTTOM).contains(&ly) {
                    let i = c.scroll + ((ly - TAPE_TOP) / ROW) as usize;
                    if i < c.now.tape.len() {
                        c.selected = Some(i);
                        c.edit.clear();
                        c.focus = if lx > 757.0 && c.now.tape[i].number() {
                            Focus::Amount(i)
                        } else {
                            Focus::Comment(i)
                        };
                    }
                }
                true
            }
            Input::Context { x, y } => on(x, y),
            Input::Press { .. } => {
                c.focus = Focus::Keys;
                false
            }
            Input::Drag { x, y } if c.drag.is_some() => {
                if let Some([dx, dy]) = c.drag {
                    c.at = Some([(x - dx).round(), (y - dy).round()]);
                }
                true
            }
            Input::Release { .. } => c.drag.take().is_some(),
            Input::Wheel(dy) if on(self.pointer.0, self.pointer.1) => {
                let max = c.max_scroll();
                c.scroll = if dy > 0.0 {
                    (c.scroll + 3).min(max)
                } else {
                    c.scroll.saturating_sub(3)
                };
                true
            }
            Input::Text(ref s) => {
                match c.focus {
                    Focus::Name => c.name.extend(s.chars().filter(|c| !c.is_control())),
                    Focus::Comment(_) | Focus::Amount(_) => c.type_tape(s),
                    Focus::Keys => {
                        for ch in s.chars() {
                            let mut b = [0; 4];
                            let ch = if ch == ',' { '.' } else { ch };
                            let t: &str = ch.encode_utf8(&mut b);
                            if let Some((key, _)) = keys().find(|k| k.0 == t) {
                                c.press(key, &words);
                            }
                        }
                    }
                }
                true
            }
            Input::Key(key, mods) => {
                let words_focus = c.focus != Focus::Keys;
                match key {
                    Key::Escape | Key::Enter if words_focus => c.focus = Focus::Keys,
                    Key::Escape => self.calc14 = None,
                    Key::Enter => c.press("=", &words),
                    Key::Backspace => match c.focus {
                        Focus::Name => {
                            c.name.pop();
                        }
                        Focus::Comment(_) | Focus::Amount(_) => c.back_tape(),
                        Focus::Keys => c.press("back", &words),
                    },
                    Key::Delete if !words_focus => c.press("CE", &words),
                    Key::Letter('z') if mods.ctrl => c.press("undo", &words),
                    Key::Letter('y') if mods.ctrl => c.press("redo", &words),
                    // Other shortcuts stay with the window (Ctrl+S, Ctrl+P …).
                    _ => return !mods.ctrl && !mods.alt,
                }
                true
            }
            _ => false,
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint_calc14(&self, p: &mut dyn Painter) {
        let Some(c) = &self.calc14 else { return };
        let (size, k) = (self.r.window_size(), self.r.ui_scale() / 1.25);
        let [ox, oy] = c.origin(size, k);
        let at = |r: [f32; 4]| {
            [
                (ox + r[0] * k).round(),
                (oy + r[1] * k).round(),
                (r[2] * k).round(),
                (r[3] * k).round(),
            ]
        };
        let style = |px: f32| TextStyle {
            size: px / 1.375 * 1.25 * k,
            bold: false,
        };
        // Text in box `r`: `side` 0 left, 1 centred, 2 right.
        let text = |p: &mut dyn Painter, s: &str, r: [f32; 4], px: f32, side: u8, ink: Rgba| {
            let st = style(px);
            let (w, h) = Estimate.measure(s, st);
            let b = at(r);
            let x = match side {
                0 => b[0],
                1 => b[0] + (b[2] - w) / 2.0,
                _ => b[0] + b[2] - w,
            };
            p.push_clip(b[0] - 1.0, b[1], b[2] + 2.0, b[3]);
            p.text(
                s,
                x.max(b[0]).round(),
                (b[1] + (b[3] - h) / 2.0).round(),
                st,
                ink,
            );
            p.pop_clip();
        };
        let panel = |p: &mut dyn Painter, r: [f32; 4], fill: Rgba, edge: Rgba, round: f32| {
            let b = at(r);
            let shape = rounded(b[0] + 0.5, b[1] + 0.5, b[2] - 1.0, b[3] - 1.0, round * k);
            p.path(&shape, Some(fill), Some((edge, 1.0)));
        };
        let accent = self.accent();
        panel(
            p,
            [0.0, 0.0, SIZE.0, SIZE.1],
            BG,
            Rgba(110, 110, 110, 255),
            0.0,
        );
        let b = at([1.0, 1.0, SIZE.0 - 2.0, 30.0]);
        p.fill_rect(b[0], b[1], b[2], b[3], TITLE);
        let title = self.t("pdfEditor.calculator").replace('\u{a0}', " ");
        text(p, &title, [8.0, 0.0, 400.0, 31.0], 15.0, 0, INK);
        if c.hover == Some("close") {
            let b = at([906.0, 1.0, 47.0, 30.0]);
            p.fill_rect(b[0], b[1], b[2], b[3], Rgba(0xC4, 0x2B, 0x1C, 255));
        }
        let ink = if c.hover == Some("close") { WHITE } else { INK };
        let [cx, cy, d, _] = at([929.0, 16.0, 6.0, 0.0]);
        p.path(
            &[
                PathSeg::M(cx - d, cy - d),
                PathSeg::L(cx + d, cy + d),
                PathSeg::M(cx + d, cy - d),
                PathSeg::L(cx - d, cy + d),
            ],
            None,
            Some((ink, 1.2)),
        );
        // Toolbar.
        for (id, key, x, menu) in TOOLS {
            let can = c.can(id);
            if can && c.hover == Some(id) {
                panel(p, [x - 38.0, 35.0, 76.0, 74.0], HOVER, HOVER, 3.0);
            }
            let ink = if can { INK } else { GREY };
            let glyph = match id {
                "reset" => "calcReset",
                "undo" => "undo",
                "redo" => "redo",
                "date" => "fieldDate",
                "addLine" => "calcAddLine",
                "delLine" => "calcDelLine",
                "clear" => "calcClear",
                _ => "",
            };
            if glyph.is_empty() {
                let s = if id == "decimals" {
                    if c.decimals == FLOAT {
                        "F".into()
                    } else {
                        c.decimals.to_string()
                    }
                } else {
                    match c.rounding {
                        Rounding::Up => "\u{2191}".into(),
                        Rounding::Half => "4/5".into(),
                        Rounding::Down => "\u{2193}".into(),
                    }
                };
                text(p, &s, [x - 30.0, 38.0, 60.0, 26.0], 20.0, 1, ink);
            } else {
                let [ix, iy, is, _] = at([x - 12.0, 38.0, 24.0, 24.0]);
                let i = crate::reader_icons::Ink { ink, accent: ink };
                crate::reader_icons::draw(p, glyph, ix, iy, is, i);
            }
            text(p, &self.t(key), [x - 44.0, 72.0, 88.0, 22.0], 13.0, 1, ink);
            if menu {
                let [tx, ty, s, _] = at([x - 4.0, 100.0, 4.0, 0.0]);
                p.path(
                    &[
                        PathSeg::M(tx, ty),
                        PathSeg::L(tx + 2.0 * s, ty),
                        PathSeg::L(tx + s, ty + s),
                        PathSeg::Z,
                    ],
                    Some(ink),
                    None,
                );
            }
        }
        let can = c.can("pdf");
        let fill = if can { accent } else { GREY };
        panel(p, [774.0, 45.0, 162.0, 45.0], fill, fill, 22.0);
        let to_pdf = self.t("pdfCalc14.toPdf");
        text(p, &to_pdf, [774.0, 45.0, 162.0, 45.0], 17.0, 1, WHITE);
        for r in [
            [2.0, 114.0, SIZE.0 - 4.0, 1.0],
            [417.0, 114.0, 1.0, 325.0],
            [2.0, 439.0, SIZE.0 - 4.0, 1.0],
        ] {
            let b = at(r);
            p.fill_rect(b[0], b[1], b[2].max(1.0), b[3].max(1.0), LINE);
        }
        // Display and keys.
        panel(p, [18.0, 126.0, 381.0, 51.0], WHITE, LINE, 4.0);
        text(p, &c.display(), [28.0, 128.0, 352.0, 47.0], 31.0, 2, INK);
        for (id, r) in keys() {
            let fill = if c.hover == Some(id) { HOVER } else { KEY };
            panel(p, r, fill, LINE, 0.0);
            let s = match id {
                "back" => "\u{2192}",
                "sqrt" => "\u{221a}",
                o => o,
            };
            text(p, s, r, 13.0, 1, INK);
        }
        // Tape name.
        let edge = |on: bool| if on { accent } else { LINE };
        let named = c.focus == Focus::Name;
        panel(p, [435.0, 126.0, 501.0, 51.0], WHITE, edge(named), 4.0);
        let (s, ink) = if c.name.is_empty() && !named {
            (self.t("pdfCalc14.tapeName"), GREY)
        } else {
            let bar = if named { "|" } else { "" };
            (format!("{}{bar}", c.name), INK)
        };
        text(p, &s, [445.0, 128.0, 480.0, 47.0], 25.0, 0, ink);
        // Tape.
        let cols = [435.0, 471.0, 757.0, 896.0, 936.0];
        panel(p, [435.0, 189.0, 501.0, 28.0], KEY, LINE, 0.0);
        for (j, key) in ["pdfCalc14.comment", "pdfCalc14.amount", "pdfCalc14.op"]
            .into_iter()
            .enumerate()
        {
            let r = [cols[j + 1], 189.0, cols[j + 2] - cols[j + 1], 28.0];
            panel(p, r, KEY, LINE, 0.0);
            text(p, &self.t(key), r, 12.0, 1, INK);
        }
        let marks = c.marks();
        for (n, (i, l)) in c
            .now
            .tape
            .iter()
            .enumerate()
            .skip(c.scroll)
            .take(FIT)
            .enumerate()
        {
            let y = TAPE_TOP + n as f32 * ROW;
            let (number, ink) = marks[i];
            let on = c.selected == Some(i);
            for j in 0..4 {
                let r = [cols[j], y - 1.0, cols[j + 1] - cols[j] + 1.0, ROW + 1.0];
                let fill = if j == 0 { KEY } else { WHITE };
                panel(p, r, fill, LINE, 0.0);
            }
            if let Some(n) = number {
                let r = [cols[0], y, cols[1] - cols[0], ROW];
                text(p, &n.to_string(), r, 12.0, 1, ink);
            }
            let bar = if on && c.focus == Focus::Comment(i) {
                "|"
            } else {
                ""
            };
            let r = [cols[1] + 6.0, y, cols[2] - cols[1] - 10.0, ROW];
            text(p, &format!("{}{bar}", l.comment), r, 12.0, 0, ink);
            let amount = if on && c.focus == Focus::Amount(i) {
                format!("{}|", c.edit)
            } else {
                c.amount(l)
            };
            let r = [cols[2] + 4.0, y, cols[3] - cols[2] - 11.0, ROW];
            text(p, &amount, r, 12.0, 2, ink);
            let r = [cols[3], y, cols[4] - cols[3], ROW];
            text(p, l.op, r, 12.0, 1, ink);
            if on {
                panel(
                    p,
                    [cols[0], y - 1.0, 502.0, ROW + 1.0],
                    Rgba(0, 0, 0, 0),
                    accent,
                    0.0,
                );
            }
        }
        let memory = format!("{} = {}", self.t("pdfCalc14.memory"), c.text(c.now.memory));
        text(p, &memory, [19.0, 444.0, 500.0, 26.0], 15.0, 0, INK);
        self.r.paint_open_menu(p);
    }
}

#[cfg(test)]
mod tests {
    use super::{Calc, Rounding, Words, FLOAT};
    use crate::editor_fields12::tests::form_window;
    use crate::editor_tests::{Fixed, Rec};
    use crate::{EditorWindow, Input, Key, Mods};

    fn words() -> Words {
        Words {
            total: "Total".into(),
            subtotal: "Subtotal".into(),
            grand: "Grand Total".into(),
        }
    }

    fn keys(c: &mut Calc, s: &str) {
        for k in s.split(' ') {
            c.press(k, &words());
        }
    }

    fn rows(c: &Calc) -> Vec<String> {
        c.now
            .tape
            .iter()
            .map(|l| format!("{}|{}|{}", l.comment, c.amount(l), l.op))
            .collect()
    }

    fn tape(s: &str) -> Vec<String> {
        let mut c = Calc::default();
        keys(&mut c, s);
        rows(&c)
    }

    /// The tapes read off the reference for the same keys.
    #[test]
    fn the_tape_matches_the_reference() {
        assert_eq!(
            tape("1 2 + 3 + 5 - ="),
            ["|12.00|+", "|3.00|+", "|5.00|-", "Total|10.00|="]
        );
        assert_eq!(
            tape("1 0 0 * 3 ="),
            ["|100.00|+", "|3.00|*", "Total|300.00|="]
        );
        assert_eq!(
            tape("2 + 3 * 4 ="),
            ["|2.00|+", "|3.00|+", "|4.00|*", "Total|14.00|="]
        );
        assert_eq!(
            tape("2 0 0 + 1 0 % ="),
            ["|200.00|+", "10.00 %|20.0000|+/-"]
        );
        assert_eq!(
            tape("2 0 0 + 1 0 % + 3 + ST GT"),
            [
                "|200.00|+",
                "10.00 %|20.0000|+",
                "|3.00|+",
                "Subtotal|223.00|S"
            ]
        );
        assert_eq!(
            tape("1 + = 2 + = GT / 2 ="),
            [
                "|1.00|+",
                "Total|1.00|=",
                "|2.00|+",
                "Total|2.00|=",
                "Grand Total|3.00|G",
                "|3.00|+",
                "|2.00|/",
                "Total|1.50|="
            ]
        );
    }

    #[test]
    fn rows_can_be_added_changed_and_removed() {
        let mut c = Calc::default();
        keys(&mut c, "1 0 0 * 3 =");
        c.selected = Some(0);
        keys(&mut c, "addLine");
        // As on the reference: × now belongs to the new number.
        assert_eq!(
            rows(&c),
            ["|100.00|+", "|0.00|+", "|3.00|*", "Total|100.00|="]
        );
        c.type_tape("12.5");
        assert_eq!(rows(&c)[3], "Total|137.50|=");
        c.back_tape();
        c.back_tape();
        assert_eq!(rows(&c)[3], "Total|136.00|=");
        keys(&mut c, "delLine");
        assert_eq!(rows(&c)[2], "Total|300.00|=");
        keys(&mut c, "undo");
        assert_eq!(rows(&c)[3], "Total|136.00|=");
    }

    #[test]
    fn keys_memory_and_undo() {
        let mut c = Calc::default();
        keys(&mut c, "8 / 4 = + 1 =");
        // The total starts the next calculation.
        assert_eq!(c.display(), "3.00");
        let n = c.now.tape.len();
        keys(&mut c, "undo undo");
        assert_eq!(c.now.tape.len(), n - 2);
        keys(&mut c, "redo redo");
        assert_eq!(c.now.tape.len(), n);
        let mut c = Calc::default();
        keys(&mut c, "5 / 0 =");
        assert_eq!(c.display(), "Error");
        keys(&mut c, "C 9 MS CE MR sqrt");
        assert_eq!(c.display(), "3.00");
        keys(&mut c, "C 1 . 2 5 back +/-");
        assert_eq!(c.display(), "-1.20");
    }

    #[test]
    fn rounding_and_decimals_follow_the_menus() {
        let mut c = Calc::default();
        assert_eq!(c.text(0.1 + 0.2), "0.30");
        assert_eq!(c.text(-2.345), "-2.35");
        c.rounding = Rounding::Down;
        assert_eq!(c.text(1.999), "1.99");
        c.rounding = Rounding::Up;
        c.decimals = 0;
        assert_eq!((c.text(1.1), c.text(2.0)), ("2".into(), "2".into()));
        c.decimals = FLOAT;
        assert_eq!((c.text(0.1 + 0.2), c.text(4.0)), ("0.3".into(), "4".into()));
    }

    #[test]
    fn the_window_takes_keys_and_puts_the_tape_on_the_page() {
        let mut w: EditorWindow = form_window(1);
        w.run("cm.calculator", &Fixed);
        assert!(w.r.enabled("cm.calculator"));
        w.handle(Input::Text("7*6".into()), &Fixed);
        w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
        let mut p = Rec::default();
        w.paint(&mut p);
        assert!(p.texts.iter().any(|t| t == "42.00"));
        let before = w.view().expect("view").doc().annotations().len();
        w.calc14_run("pdf", [0.0; 4]);
        let list = w.view().expect("view").doc().annotations();
        assert_eq!(list.len(), before + 1);
        assert!(list.iter().any(|a| a.contents.contains("Total\t42.00\t=")));
        // The menus set the choices.
        w.run("calc14.3", &Fixed);
        assert_eq!(w.calc14.as_ref().map(Calc::display), Some("42.000".into()));
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        assert!(w.calc14.is_none());
    }
}
