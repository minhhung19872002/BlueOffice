//! Text of shapes: plain-text editing that keeps run formatting, and
//! shape-level character/paragraph formatting (ECMA-376 Part 1, §21.1.2).
//!
//! Editing text format: paragraphs are separated by `\n`, line breaks inside a
//! paragraph (§21.1.2.2.1 br) are `\u{b}`.

use bo_model::slide::{
    Bullet, Color, Fill, ParaProps, Paragraph, RunProps, Spacing, TextBody, TextRun,
};
use serde::{Deserialize, Serialize};

/// Line-break character of the editing format.
pub const BR: char = '\u{b}';

/// Paragraph text in the editing format.
pub fn para_text(p: &Paragraph) -> String {
    let mut s = String::new();
    for r in &p.runs {
        match r {
            TextRun::Run { text, .. } | TextRun::Field { text, .. } => s.push_str(text),
            TextRun::Break { .. } => s.push(BR),
            TextRun::Other(_) => {}
        }
    }
    s
}

/// Text body in the editing format.
pub fn body_text(t: &TextBody) -> String {
    t.paragraphs
        .iter()
        .map(para_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

fn slice_chars(s: &str, from: usize, to: usize) -> String {
    s.chars().skip(from).take(to.saturating_sub(from)).collect()
}

/// Length in characters of a run in the editing format.
pub(super) fn run_len(r: &TextRun) -> usize {
    match r {
        TextRun::Run { text, .. } | TextRun::Field { text, .. } => char_len(text),
        TextRun::Break { .. } => 1,
        TextRun::Other(_) => 0,
    }
}

fn run_props(r: &TextRun) -> Option<&RunProps> {
    match r {
        TextRun::Run { props, .. } | TextRun::Break { props } | TextRun::Field { props, .. } => {
            Some(props)
        }
        TextRun::Other(_) => None,
    }
}

/// Runs covering characters `[from, to)`; zero-length runs at position `q`
/// are kept when `keep_zero(q)`.
fn keep_range(
    runs: &[TextRun],
    from: usize,
    to: usize,
    keep_zero: impl Fn(usize) -> bool,
) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut pos = 0;
    for r in runs {
        let len = run_len(r);
        let (a, b) = (pos, pos + len);
        pos = b;
        if len == 0 {
            if keep_zero(a) {
                out.push(r.clone());
            }
            continue;
        }
        let (s, e) = (a.max(from), b.min(to));
        if s >= e {
            continue;
        }
        if s == a && e == b {
            out.push(r.clone());
            continue;
        }
        // Partially kept: text runs are cut, a cut field becomes plain text.
        match r {
            TextRun::Run { props, text } | TextRun::Field { props, text, .. } => {
                out.push(TextRun::Run {
                    props: props.clone(),
                    text: slice_chars(text, s - a, e - a),
                });
            }
            _ => out.push(r.clone()),
        }
    }
    out
}

/// Props of the character at `pos` (or the one before when at the end).
fn props_at(p: &Paragraph, pos: usize) -> RunProps {
    // Typing continues the run of the character before the caret (the first
    // run at the very start).
    let mut at = 0;
    let mut last: Option<&RunProps> = None;
    for r in &p.runs {
        let len = run_len(r);
        if let (Some(rp), true) = (run_props(r), len > 0) {
            if (pos > at && pos <= at + len) || (pos == 0 && at == 0) {
                return rp.clone();
            }
            last = Some(rp);
        }
        at += len;
    }
    last.cloned()
        .or_else(|| p.end_props.clone())
        .unwrap_or_default()
}

/// Runs for inserted plain text.
fn text_runs(text: &str, props: &RunProps) -> Vec<TextRun> {
    let mut out = Vec::new();
    for (i, part) in text.split(BR).enumerate() {
        if i > 0 {
            out.push(TextRun::Break {
                props: props.clone(),
            });
        }
        if !part.is_empty() {
            out.push(TextRun::Run {
                props: props.clone(),
                text: part.to_owned(),
            });
        }
    }
    out
}

/// Merge neighbouring text runs with equal properties.
pub(super) fn merge_runs(runs: Vec<TextRun>) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len());
    for r in runs {
        if let (
            Some(TextRun::Run {
                props: pa,
                text: ta,
            }),
            TextRun::Run { props, text },
        ) = (out.last_mut(), &r)
        {
            if pa == props {
                ta.push_str(text);
                continue;
            }
        }
        out.push(r);
    }
    out
}

/// Change the text of a paragraph keeping the runs around the edit.
pub(super) fn edit_paragraph(p: &Paragraph, new: &str) -> Paragraph {
    let old = para_text(p);
    if old == new {
        return p.clone();
    }
    let oc: Vec<char> = old.chars().collect();
    let nc: Vec<char> = new.chars().collect();
    let prefix = oc.iter().zip(&nc).take_while(|(a, b)| a == b).count();
    let max_suffix = oc.len().min(nc.len()) - prefix;
    let suffix = oc
        .iter()
        .rev()
        .zip(nc.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a == b)
        .count();
    let old_tail = oc.len() - suffix;
    let middle: String = nc[prefix..nc.len() - suffix].iter().collect();
    let props = props_at(p, prefix);
    let mut runs = keep_range(&p.runs, 0, prefix, |q| q <= prefix);
    runs.extend(text_runs(&middle, &props));
    runs.extend(keep_range(&p.runs, old_tail, oc.len(), |q| {
        q > prefix && q >= old_tail
    }));
    Paragraph {
        props: p.props.clone(),
        runs: merge_runs(runs),
        end_props: p.end_props.clone(),
    }
}

/// New paragraph formatted like `base` (its paragraph and last run properties).
fn paragraph_like(base: Option<&Paragraph>, text: &str) -> Paragraph {
    let props = base
        .map(|b| props_at(b, char_len(&para_text(b))))
        .unwrap_or_default();
    Paragraph {
        props: base.and_then(|b| b.props.clone()),
        runs: text_runs(text, &props),
        end_props: base
            .and_then(|b| b.end_props.clone())
            .or_else(|| Some(props.clone())),
    }
}

/// Replace the text of a body; unchanged paragraphs stay as they are and the
/// formatting of edited ones is kept around the change.
pub fn set_text(tb: &mut TextBody, text: &str) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let old = std::mem::take(&mut tb.paragraphs);
    let old_text: Vec<String> = old.iter().map(para_text).collect();
    let pre = old_text
        .iter()
        .zip(&lines)
        .take_while(|(a, b)| a.as_str() == **b)
        .count();
    let max_suf = old.len().min(lines.len()) - pre;
    let suf = old_text
        .iter()
        .rev()
        .zip(lines.iter().rev())
        .take(max_suf)
        .take_while(|(a, b)| a.as_str() == **b)
        .count();
    let old_mid = &old[pre..old.len() - suf];
    let new_mid = &lines[pre..lines.len() - suf];
    let mut out: Vec<Paragraph> = old[..pre].to_vec();
    for (j, line) in new_mid.iter().enumerate() {
        if let Some(p) = old_mid.get(j) {
            out.push(edit_paragraph(p, line));
        } else {
            let base = old_mid.last().or(out.last()).or(old.first());
            out.push(paragraph_like(base, line));
        }
    }
    out.extend_from_slice(&old[old.len() - suf..]);
    if out.is_empty() {
        out.push(paragraph_like(old.first(), ""));
    }
    tb.paragraphs = out;
}

/// Character / paragraph formatting command.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TextFormat {
    /// Bold (§21.1.2.3.9 rPr@b).
    Bold {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// Italic (§21.1.2.3.9 rPr@i).
    Italic {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// Single underline (§21.1.2.3.9 rPr@u).
    Underline {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// §21.1.2.3.9 rPr@strike.
    Strike {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// Font size in points.
    Size {
        /// The size (points).
        points: f64,
    },
    /// Grow/shrink by `points`.
    SizeBy {
        /// Signed change (points).
        points: f64,
    },
    /// Text Shadow (Home > Font): §20.1.8.49 outerShdw in the run's effectLst, as the
    /// reference writes it (3 pt blur and distance at 45°, black at 43 %).
    Shadow {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// Text box options of Home > Paragraph (§21.1.2.1.1 bodyPr): Align Text (`anchor`
    /// t / ctr / b), Text Direction (`vert` horz / vert / vert270 / wordArtVert) and Columns
    /// (`numCol`); `None` leaves one as it is.
    Body {
        /// §21.1.10.60 ST_TextAnchoringType.
        #[serde(default)]
        anchor: Option<String>,
        /// §21.1.10.83 ST_TextVerticalType.
        #[serde(default)]
        vert: Option<String>,
        /// 1–16 columns.
        #[serde(default)]
        columns: Option<i32>,
    },
    /// Increase / Decrease Font Size: each run to the next size of the reference
    /// presentation app's list (see [`font_size_step`]).
    SizeStep {
        /// Larger (else smaller).
        up: bool,
    },
    /// Text colour (§20.1.2.3.32 srgbClr).
    Color {
        /// `RRGGBB`; `None` = inherit.
        hex: Option<String>,
    },
    /// Text colour or highlight from the theme (§20.1.2.3.29 schemeClr).
    ThemeColor {
        /// The §21.1.2.3.4 highlight, not the text itself.
        #[serde(default)]
        highlight: bool,
        /// The colour.
        color: super::shape_paint::PaintColor,
    },
    /// §21.1.2.3.4 highlight.
    Highlight {
        /// `RRGGBB`; `None` = no highlight.
        hex: Option<String>,
    },
    /// §21.1.2.3.7 latin typeface.
    Font {
        /// Typeface name.
        typeface: String,
    },
    /// Paragraph alignment (§21.1.2.2.7 pPr@algn).
    Align {
        /// The alignment.
        align: Align,
    },
    /// Bullets (§21.1.2.4.3 buChar / §21.1.2.4.8 buNone).
    Bullets {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// §21.1.2.4.1 buAutoNum (`arabicPeriod`).
    Numbering {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// A bullet of the library, its size, colour or first number (§21.1.2.4).
    Bullet {
        /// What changes.
        bullet: super::bullets::BulletFormat,
    },
    /// Change the list level (§21.1.2.2.7 pPr@lvl) by `delta` (Tab / Shift+Tab).
    Level {
        /// Levels to add (negative to outdent).
        delta: i32,
    },
    /// §21.1.2.2.10 lnSpc as a multiple of single spacing (1.0, 1.5, 2.0, …).
    LineSpacing {
        /// The multiple.
        value: f64,
    },
    /// Paragraph dialog: indents and spacing in points (§21.1.2.2.7 pPr@marL / @indent,
    /// §21.1.2.2.10 spcBef / spcAft / lnSpc spcPts); `line_exact` replaces a multiple.
    Paragraph {
        /// The values.
        values: ParaValues,
    },
    /// Tab stops (§21.1.2.2.14 tabLst) and the distance of the default ones.
    Tabs {
        /// The stops.
        values: super::tabs::TabValues,
    },
    /// Superscript / subscript (§21.1.2.3.9 rPr@baseline, ST_Percentage): positive raises,
    /// negative lowers, 0 puts the text back on the line.
    Baseline {
        /// Shift in 1/1000 % of the font size (30000 = superscript, -25000 = subscript).
        value: i32,
    },
    /// Capitalisation (§21.1.2.3.9 rPr@cap, §21.1.10.64 ST_TextCapsType).
    Caps {
        /// `small` / `all`; absent or `none` removes it.
        value: Option<String>,
    },
    /// Character spacing (§21.1.2.3.9 rPr@spc, ST_TextPoint).
    Spacing {
        /// Points added between characters (negative condenses; 0 = normal).
        points: f64,
    },
    /// Double strikethrough (§21.1.10.79 ST_TextStrikeType `dblStrike`).
    DoubleStrike {
        /// New state; toggles when absent.
        value: Option<bool>,
    },
    /// Review > Language: the proofing language of the text (§21.1.2.3.9 rPr@lang, a BCP 47
    /// tag); `None` marks it not to be checked (rPr@noProof).
    Lang {
        /// Language tag (`en-US`, `vi-VN`, …).
        #[serde(default)]
        lang: Option<String>,
    },
    /// Reset the character formatting (Ctrl+Space): the runs take what the placeholder,
    /// layout and master give them (§21.1.2.3.9 rPr attributes and fill / font children
    /// removed; language and links stay).
    ClearChar,
    /// Character formatting taken by the format painter (not part of the JSON bridge).
    #[serde(skip)]
    Paint(Box<RunProps>),
}

impl TextFormat {
    /// Applies to whole paragraphs (not to a character range).
    pub fn is_paragraph(&self) -> bool {
        matches!(
            self,
            TextFormat::Align { .. }
                | TextFormat::Bullets { .. }
                | TextFormat::Numbering { .. }
                | TextFormat::Bullet { .. }
                | TextFormat::Level { .. }
                | TextFormat::LineSpacing { .. }
                | TextFormat::Paragraph { .. }
                | TextFormat::Tabs { .. }
                | TextFormat::Body { .. }
        )
    }
}

/// Paragraph alignment (§21.1.10.59 ST_TextAlignType).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    /// `l`: flush left.
    Left,
    /// `ctr`: centred.
    Center,
    /// `r`: flush right.
    Right,
    /// `just` (and the other justified variants).
    Justify,
    /// `dist`: every line, also between the letters.
    Distribute,
}

impl Align {
    pub(super) fn code(self) -> &'static str {
        match self {
            Align::Left => "l",
            Align::Center => "ctr",
            Align::Right => "r",
            Align::Justify => "just",
            Align::Distribute => "dist",
        }
    }
    /// Alignment of an `algn` attribute value (left when absent or unknown).
    pub fn of(code: Option<&str>) -> Align {
        match code {
            Some("ctr") => Align::Center,
            Some("r") => Align::Right,
            Some("just" | "justLow") => Align::Justify,
            Some("dist" | "thaiDist") => Align::Distribute,
            _ => Align::Left,
        }
    }
}

/// Effective formatting at the caret / selection start (ribbon state).
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FormatState {
    /// A text-bearing shape is selected (formatting commands apply).
    pub has_text: bool,
    /// Bold is on.
    pub bold: bool,
    /// Italic is on.
    pub italic: bool,
    /// Underline is on.
    pub underline: bool,
    /// Strikethrough is on.
    pub strike: bool,
    /// Points.
    pub size: Option<f64>,
    /// Text colour `RRGGBB` (`None` = inherited / not resolvable).
    pub color: Option<String>,
    /// Highlight colour `RRGGBB` (`None` = none).
    pub highlight: Option<String>,
    /// Latin typeface as written (theme fonts resolved).
    pub font: Option<String>,
    /// Paragraph alignment.
    pub align: Option<Align>,
    /// The paragraph has bullets.
    pub bullets: bool,
    /// The paragraph is auto-numbered.
    pub numbering: bool,
    /// The bullet in full (Bullets and Numbering).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bullet: Option<super::bullets::BulletFormat>,
    /// List level, 0-based.
    pub level: u8,
    /// Line spacing multiple (`None` = single / points).
    pub line_spacing: Option<f64>,
    /// Baseline shift in 1/1000 % (0 = on the line; §21.1.2.3.9 rPr@baseline).
    pub baseline: i32,
    /// Capitalisation (`small` / `all`; `None` = as typed).
    pub caps: Option<String>,
    /// Character spacing in points (`None` = normal).
    pub spacing: Option<f64>,
    /// Double strikethrough.
    pub double_strike: bool,
    /// Text shadow (an outer shadow in the run's effectLst).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadow: bool,
    /// Paragraph values the Paragraph dialog starts from (effective, points): left margin
    /// (§21.1.2.2.7 pPr@marL), first-line indent (pPr@indent, negative = hanging), space
    /// before / after (§21.1.2.2.10 spcBef / spcAft as points) and an exact line spacing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<ParaValues>,
    /// Tab stops of the paragraph.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<super::tabs::TabValues>,
}

/// Paragraph indents and spacing in points (Paragraph dialog).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParaValues {
    /// Before text (left margin).
    pub before_text: f64,
    /// First line: positive indents, negative hangs.
    pub first_line: f64,
    /// Space before; `None` when given as a percentage of the font size.
    pub space_before: Option<f64>,
    /// Space after; `None` when given as a percentage.
    pub space_after: Option<f64>,
    /// Exact line spacing (points); `None` for a multiple ([`FormatState::line_spacing`]).
    pub line_exact: Option<f64>,
}

/// Parse `RRGGBB` (with or without `#`).
pub fn parse_hex(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

/// Font sizes Increase / Decrease Font Size step through (points), as measured on the
/// reference presentation app; above the last one a step is 20 % (×1.2 rounded, 96 → 115 →
/// 138 → 166 …; 100 → 120), below the first it stops at 1.
const SIZE_STEPS: [f64; 31] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0,
    24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 54.0, 60.0, 66.0, 72.0, 80.0, 88.0, 96.0,
];

/// The next size up or down from `cur` points (Ctrl+Shift+> / Ctrl+Shift+<, Ctrl+] / Ctrl+[).
pub fn font_size_step(cur: f64, up: bool) -> f64 {
    let last = SIZE_STEPS[SIZE_STEPS.len() - 1];
    let next = if up {
        if cur >= last - 1e-6 {
            (cur * 1.2).round()
        } else {
            SIZE_STEPS
                .iter()
                .copied()
                .find(|s| *s > cur + 1e-6)
                .unwrap_or(last)
        }
    } else if cur > last + 1e-6 {
        (cur / 1.2).round().max(last)
    } else {
        SIZE_STEPS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < cur - 1e-6)
            .unwrap_or(1.0)
    };
    // ST_TextFontSize: 1–4000 pt.
    next.clamp(1.0, 4000.0)
}

/// The run has an outer text shadow (§20.1.8.26 effectLst / §20.1.8.49 outerShdw).
pub fn has_shadow(r: &RunProps) -> bool {
    r.extra
        .iter()
        .any(|e| e.xml.local() == "effectLst" && e.xml.elements().any(|c| c.local() == "outerShdw"))
}

/// Give a run the Text Shadow the reference writes, or take its effects away.
fn set_shadow(r: &mut RunProps, on: bool) {
    use bo_drawingml::dom::El;
    r.extra.retain(|e| e.xml.local() != "effectLst");
    if on {
        let xml = El::new("a:effectLst")
            .child(
                El::new("a:outerShdw")
                    .a("blurRad", 38_100)
                    .a("dist", 38_100)
                    .a("dir", 2_700_000)
                    .a("algn", "tl")
                    .child(
                        El::new("a:srgbClr")
                            .a("val", "000000")
                            .child(El::new("a:alpha").a("val", 43_137).0)
                            .0,
                    )
                    .0,
            )
            .0;
        r.extra.push(bo_model::slide::Extra {
            key: bo_drawingml::text::rpr_key("a:effectLst"),
            xml,
        });
        r.extra.sort_by_key(|e| e.key);
    }
}

pub(super) type RunChange = Box<dyn Fn(&mut RunProps)>;

/// The run-property change of a character format (`None` for paragraph formats).
pub(super) fn run_change(
    f: &TextFormat,
    state: &FormatState,
    default_size: f64,
) -> Option<RunChange> {
    let toggle = |v: Option<bool>, cur: bool| v.unwrap_or(!cur);
    match f {
        TextFormat::Bold { value } => {
            let v = toggle(*value, state.bold);
            Some(Box::new(move |r: &mut RunProps| r.b = Some(v)))
        }
        TextFormat::Italic { value } => {
            let v = toggle(*value, state.italic);
            Some(Box::new(move |r: &mut RunProps| r.i = Some(v)))
        }
        TextFormat::Underline { value } => {
            let v = toggle(*value, state.underline);
            // §21.1.10.82 ST_TextUnderlineType: `sng` / `none`.
            Some(Box::new(move |r: &mut RunProps| {
                r.u = Some(if v { "sng" } else { "none" }.to_owned());
            }))
        }
        TextFormat::Strike { value } => {
            let v = toggle(*value, state.strike);
            // §21.1.10.79 ST_TextStrikeType: `sngStrike` / `noStrike`.
            Some(Box::new(move |r: &mut RunProps| {
                r.strike = Some(if v { "sngStrike" } else { "noStrike" }.to_owned());
            }))
        }
        TextFormat::Size { points } => {
            let sz = (points.clamp(1.0, 4000.0) * 100.0).round() as i32;
            Some(Box::new(move |r: &mut RunProps| r.sz = Some(sz)))
        }
        TextFormat::SizeBy { points } => {
            let delta = *points;
            let base = state.size.unwrap_or(default_size);
            Some(Box::new(move |r: &mut RunProps| {
                let cur = r.sz.map_or(base, |s| f64::from(s) / 100.0);
                r.sz = Some(((cur + delta).clamp(1.0, 4000.0) * 100.0).round() as i32);
            }))
        }
        TextFormat::Shadow { value } => {
            let on = toggle(*value, state.shadow);
            Some(Box::new(move |r: &mut RunProps| set_shadow(r, on)))
        }
        TextFormat::SizeStep { up } => {
            let up = *up;
            let base = state.size.unwrap_or(default_size);
            Some(Box::new(move |r: &mut RunProps| {
                let cur = r.sz.map_or(base, |s| f64::from(s) / 100.0);
                r.sz = Some((font_size_step(cur, up) * 100.0).round() as i32);
            }))
        }
        TextFormat::Color { hex } => {
            let c = hex.as_deref().and_then(parse_hex);
            Some(Box::new(move |r: &mut RunProps| {
                r.fill = c.map(|v| Fill::Solid(Color::srgb(v)));
            }))
        }
        TextFormat::ThemeColor { highlight, color } => {
            // A name that is no theme colour changes nothing.
            let c = super::shape_paint::color_of(color).ok()?;
            let highlight = *highlight;
            Some(Box::new(move |r: &mut RunProps| {
                if highlight {
                    r.highlight = Some(c.clone());
                } else {
                    r.fill = Some(Fill::Solid(c.clone()));
                }
            }))
        }
        TextFormat::Highlight { hex } => {
            let c = hex.as_deref().and_then(parse_hex);
            Some(Box::new(move |r: &mut RunProps| {
                r.highlight = c.map(Color::srgb);
            }))
        }
        TextFormat::Baseline { value } => {
            let v = (*value).clamp(-100_000, 100_000);
            Some(Box::new(move |r: &mut RunProps| {
                r.baseline = (v != 0).then_some(v);
            }))
        }
        TextFormat::Caps { value } => {
            let v = value.clone().filter(|c| c == "small" || c == "all");
            Some(Box::new(move |r: &mut RunProps| r.cap.clone_from(&v)))
        }
        TextFormat::Spacing { points } => {
            let spc = (points.clamp(-1584.0, 1584.0) * 100.0).round() as i32;
            Some(Box::new(move |r: &mut RunProps| {
                r.spc = (spc != 0).then_some(spc);
            }))
        }
        TextFormat::DoubleStrike { value } => {
            let v = toggle(*value, state.double_strike);
            // §21.1.10.79 ST_TextStrikeType: `dblStrike` / `noStrike`.
            Some(Box::new(move |r: &mut RunProps| {
                r.strike = Some(if v { "dblStrike" } else { "noStrike" }.to_owned());
            }))
        }
        TextFormat::Lang { lang } => {
            let lang = lang.clone().filter(|l| !l.trim().is_empty());
            Some(Box::new(move |r: &mut RunProps| {
                r.attrs.retain(|(k, _)| k != "noProof");
                match &lang {
                    Some(l) => r.lang = Some(l.clone()),
                    None => r.attrs.push(("noProof".into(), "1".into())),
                }
            }))
        }
        TextFormat::ClearChar => Some(Box::new(|r: &mut RunProps| {
            paint_run(r, &RunProps::default());
        })),
        TextFormat::Paint(p) => {
            let p = (**p).clone();
            Some(Box::new(move |r: &mut RunProps| paint_run(r, &p)))
        }
        TextFormat::Font { typeface } => {
            let tf = typeface.trim().to_owned();
            Some(Box::new(move |r: &mut RunProps| {
                r.latin = if tf.is_empty() {
                    None
                } else {
                    Some(bo_model::slide::TextFont {
                        typeface: tf.clone(),
                        attrs: Vec::new(),
                    })
                };
            }))
        }
        _ => None,
    }
}

/// Character formatting of `from` onto `to` (format painter): the visible attributes are
/// replaced, the language and unmodelled children (links) stay.
fn paint_run(to: &mut RunProps, from: &RunProps) {
    to.sz = from.sz;
    to.b = from.b;
    to.i = from.i;
    to.u.clone_from(&from.u);
    to.strike.clone_from(&from.strike);
    to.baseline = from.baseline;
    to.spc = from.spc;
    to.cap.clone_from(&from.cap);
    to.line.clone_from(&from.line);
    to.fill.clone_from(&from.fill);
    to.highlight.clone_from(&from.highlight);
    to.latin.clone_from(&from.latin);
    to.ea.clone_from(&from.ea);
    to.cs.clone_from(&from.cs);
    // Text effects (shadow) follow too (§20.1.8.26 effectLst).
    to.extra.retain(|e| e.xml.local() != "effectLst");
    to.extra.extend(
        from.extra
            .iter()
            .filter(|e| e.xml.local() == "effectLst")
            .cloned(),
    );
    to.extra.sort_by_key(|e| e.key);
}

/// Hanging indent step of a list level (0.375 in).
const LEVEL_STEP: i64 = 342_900;

/// Apply a paragraph format to one paragraph.
fn para_change(p: &mut Paragraph, f: &TextFormat, state: &FormatState) {
    let pp = p.props.get_or_insert_with(ParaProps::default);
    let lvl = pp.lvl.unwrap_or(0);
    props_change(pp, lvl, f, state);
    if p.props
        .as_ref()
        .is_some_and(|pp| *pp == ParaProps::default())
    {
        p.props = None;
    }
}

/// Apply a paragraph format to the properties of a paragraph, or of a level of a list
/// style (§21.1.2.4.13 lvl1pPr…), of list level `lvl` (0-based).
pub(super) fn props_change(pp: &mut ParaProps, lvl: u8, f: &TextFormat, state: &FormatState) {
    let toggle = |v: Option<bool>, cur: bool| v.unwrap_or(!cur);
    let lvl = i64::from(lvl);
    match f {
        TextFormat::Align { align } => {
            pp.algn = Some(align.code().into());
        }
        TextFormat::Bullets { value } | TextFormat::Numbering { value } => {
            let numbering = matches!(f, TextFormat::Numbering { .. });
            let cur = if numbering {
                state.numbering
            } else {
                state.bullets
            };
            if toggle(*value, cur) {
                pp.bullet = Some(if numbering {
                    // §21.1.2.4.1 buAutoNum, §21.1.10.61 ST_TextAutonumberScheme.
                    Bullet::AutoNum {
                        scheme: "arabicPeriod".into(),
                        start_at: None,
                    }
                } else {
                    // §21.1.2.4.3 buChar with a hanging indent of 0.375 in.
                    Bullet::Char("•".into())
                });
                if pp.mar_l.is_none() {
                    pp.mar_l = Some(LEVEL_STEP * (lvl + 1));
                }
                if pp.indent.is_none() {
                    pp.indent = Some(-LEVEL_STEP);
                }
            } else {
                // §21.1.2.4.8 buNone.
                pp.bullet = Some(Bullet::None);
                if pp.indent.is_some_and(|i| i < 0) {
                    pp.indent = Some(0);
                }
                if pp.mar_l == Some(LEVEL_STEP * (lvl + 1)) {
                    pp.mar_l = Some(0);
                }
            }
        }
        TextFormat::Bullet { bullet } => super::bullets::apply(pp, lvl, bullet, state),
        TextFormat::Level { delta } => {
            let old = i32::from(pp.lvl.unwrap_or(0));
            let new = (old + delta).clamp(0, 8);
            if new != old {
                pp.lvl = if new == 0 { None } else { Some(new as u8) };
                // An explicit left margin follows the level.
                if let Some(m) = pp.mar_l {
                    pp.mar_l = Some((m + i64::from(new - old) * LEVEL_STEP).max(0));
                }
            }
        }
        TextFormat::LineSpacing { value } => {
            let pct = (value.clamp(0.1, 10.0) * 100_000.0).round() as i32;
            pp.ln_spc = Some(Spacing::Percent(pct));
        }
        TextFormat::Tabs { values } => values.apply(pp),
        TextFormat::Paragraph { values: v } => {
            // ST_Coordinate32 EMU for marL (0–51 206 400) / indent (±51 206 400).
            let emu = |pt: f64| (pt * 12_700.0).round() as i64;
            pp.mar_l = Some(emu(v.before_text).clamp(0, 51_206_400));
            pp.indent = Some(emu(v.first_line).clamp(-51_206_400, 51_206_400));
            // ST_TextSpacingPoint: 0–158 400 hundredths of a point.
            let pts = |pt: f64| Spacing::Points((pt * 100.0).round().clamp(0.0, 158_400.0) as i32);
            if let Some(b) = v.space_before {
                pp.spc_bef = Some(pts(b));
            }
            if let Some(a) = v.space_after {
                pp.spc_aft = Some(pts(a));
            }
            if let Some(l) = v.line_exact {
                pp.ln_spc = Some(pts(l));
            }
        }
        _ => {}
    }
}

fn change_run(r: &mut TextRun, ch: &RunChange) {
    match r {
        TextRun::Run { props, .. } | TextRun::Break { props } | TextRun::Field { props, .. } => {
            ch(props);
        }
        TextRun::Other(_) => {}
    }
}

/// Apply a resolved formatting change to every run of a body.
pub fn apply_format(tb: &mut TextBody, f: &TextFormat, state: &FormatState, default_size: f64) {
    if body_change(tb, f) {
        return;
    }
    let rpr_change = run_change(f, state, default_size);
    for p in &mut tb.paragraphs {
        if let Some(ch) = &rpr_change {
            for r in &mut p.runs {
                change_run(r, ch);
            }
            ch(p.end_props.get_or_insert_with(RunProps::default));
        }
        if f.is_paragraph() {
            para_change(p, f, state);
        }
    }
}

/// Apply a [`TextFormat::Body`] to the text box; `false` for other formats.
fn body_change(tb: &mut TextBody, f: &TextFormat) -> bool {
    let TextFormat::Body {
        anchor,
        vert,
        columns,
    } = f
    else {
        return false;
    };
    let bp = &mut tb.body_pr;
    if let Some(a) = anchor
        .as_deref()
        .filter(|a| matches!(*a, "t" | "ctr" | "b"))
    {
        bp.anchor = Some(a.to_owned());
    }
    if let Some(v) = vert
        .as_deref()
        .filter(|v| matches!(*v, "horz" | "vert" | "vert270" | "wordArtVert" | "eaVert"))
    {
        bp.vert = (v != "horz").then(|| v.to_owned());
    }
    if let Some(n) = columns {
        let n = (*n).clamp(1, 16);
        bp.num_col = (n > 1).then_some(n);
        if n > 1 && bp.spc_col.is_none() {
            // 0.1 in between columns.
            bp.spc_col = Some(91_440);
        }
    }
    true
}

/// Global character range of each paragraph in the editing text.
pub fn para_ranges(tb: &TextBody) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(tb.paragraphs.len());
    let mut at = 0;
    for p in &tb.paragraphs {
        let n = char_len(&para_text(p));
        out.push((at, at + n));
        at += n + 1;
    }
    out
}

/// Split runs so that a run boundary falls at character `at` of the paragraph
/// (fields are never split).
pub(super) fn split_at(p: &mut Paragraph, at: usize) {
    let mut pos = 0;
    let mut i = 0;
    while i < p.runs.len() {
        let len = run_len(&p.runs[i]);
        if at > pos && at < pos + len {
            if let TextRun::Run { props, text } = &p.runs[i] {
                let head = slice_chars(text, 0, at - pos);
                let tail = slice_chars(text, at - pos, len);
                let props = props.clone();
                p.runs[i] = TextRun::Run {
                    props: props.clone(),
                    text: head,
                };
                p.runs.insert(i + 1, TextRun::Run { props, text: tail });
            }
            return;
        }
        pos += len;
        i += 1;
    }
}

/// Apply a format to the characters `[start, end)` of the editing text, or —
/// for paragraph formats — to every paragraph the range touches.
pub fn apply_format_range(
    tb: &mut TextBody,
    f: &TextFormat,
    state: &FormatState,
    default_size: f64,
    start: usize,
    end: usize,
) {
    if body_change(tb, f) {
        return;
    }
    let (start, end) = (start.min(end), start.max(end));
    let ranges = para_ranges(tb);
    if f.is_paragraph() {
        for (p, &(a, b)) in tb.paragraphs.iter_mut().zip(&ranges) {
            if end >= a && start <= b {
                para_change(p, f, state);
            }
        }
        return;
    }
    let Some(ch) = run_change(f, state, default_size) else {
        return;
    };
    for (p, &(a, b)) in tb.paragraphs.iter_mut().zip(&ranges) {
        let s = start.max(a);
        let e = end.min(b);
        if s > e || (s == e && !(a == b && start <= a && end >= a)) {
            continue;
        }
        let (ls, le) = (s - a, e - a);
        if a == b {
            // Empty paragraph: the format is what new text gets.
            ch(p.end_props.get_or_insert_with(RunProps::default));
            continue;
        }
        split_at(p, ls);
        split_at(p, le);
        let mut pos = 0;
        for r in &mut p.runs {
            let len = run_len(r);
            if len > 0 && pos < le && pos + len > ls {
                change_run(r, &ch);
            }
            pos += len;
        }
        // The paragraph mark takes the format when the whole paragraph is covered.
        if ls == 0 && le == b - a {
            ch(p.end_props.get_or_insert_with(RunProps::default));
        }
        p.runs = merge_runs(std::mem::take(&mut p.runs));
    }
}

/// Change the run properties of the characters `[start, end)` of the editing
/// text: runs are split at both ends, fields are changed whole, paragraph marks
/// are left alone (hyperlinks of a text range, §21.1.2.3.5).
pub fn map_runs_range(
    tb: &mut TextBody,
    start: usize,
    end: usize,
    f: &mut dyn FnMut(&mut RunProps),
) {
    let (start, end) = (start.min(end), start.max(end));
    let ranges = para_ranges(tb);
    for (p, &(a, b)) in tb.paragraphs.iter_mut().zip(&ranges) {
        let (s, e) = (start.max(a), end.min(b));
        if s >= e {
            continue;
        }
        let (ls, le) = (s - a, e - a);
        split_at(p, ls);
        split_at(p, le);
        let mut pos = 0;
        for r in &mut p.runs {
            let len = run_len(r);
            if len > 0 && pos < le && pos + len > ls {
                if let TextRun::Run { props, .. } | TextRun::Field { props, .. } = r {
                    f(props);
                }
            }
            pos += len;
        }
        p.runs = merge_runs(std::mem::take(&mut p.runs));
    }
}

/// Paragraph index and run properties at a caret offset (the character after
/// `offset` when `forward`, else the one before it).
pub fn props_at_offset(tb: &TextBody, offset: usize, forward: bool) -> (usize, RunProps) {
    let ranges = para_ranges(tb);
    let pi = ranges
        .iter()
        .position(|&(a, b)| offset >= a && offset <= b)
        .unwrap_or(ranges.len().saturating_sub(1));
    let Some(p) = tb.paragraphs.get(pi) else {
        return (0, RunProps::default());
    };
    let local = offset.saturating_sub(ranges[pi].0);
    let pos = if forward { local + 1 } else { local };
    (pi, props_at(p, pos))
}

/// Word around a caret offset (`[a, b)` in the editing text; empty when the
/// caret is not inside a word).
pub fn word_at(text: &str, offset: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut a = offset.min(chars.len());
    let mut b = a;
    while a > 0 && is_word(chars[a - 1]) {
        a -= 1;
    }
    while b < chars.len() && is_word(chars[b]) {
        b += 1;
    }
    if a == offset || b == offset {
        // At a word edge: no word to format.
        if !(a < offset && offset < b) {
            return (offset, offset);
        }
    }
    (a, b)
}

/// UTF-16 offset → character offset.
pub fn char_offset(text: &str, utf16: usize) -> usize {
    let mut u = 0;
    for (i, c) in text.chars().enumerate() {
        if u >= utf16 {
            return i;
        }
        u += c.len_utf16();
    }
    text.chars().count()
}

/// Character offset → UTF-16 offset.
pub fn utf16_offset(text: &str, chars: usize) -> usize {
    text.chars().take(chars).map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, b: bool) -> TextRun {
        TextRun::Run {
            props: RunProps {
                b: Some(b),
                ..RunProps::default()
            },
            text: text.into(),
        }
    }

    fn body(paras: Vec<Vec<TextRun>>) -> TextBody {
        TextBody {
            paragraphs: paras
                .into_iter()
                .map(|runs| Paragraph {
                    runs,
                    ..Paragraph::default()
                })
                .collect(),
            ..TextBody::default()
        }
    }

    #[test]
    fn edit_keeps_formatting_of_untouched_runs() {
        let mut tb = body(vec![
            vec![run("Xin ", false), run("chào", true)],
            vec![run("Hai", false)],
        ]);
        set_text(&mut tb, "Xin chào bạn\nHai");
        assert_eq!(body_text(&tb), "Xin chào bạn\nHai");
        // " bạn" continues the bold run before it.
        assert_eq!(
            tb.paragraphs[0].runs,
            vec![run("Xin ", false), run("chào bạn", true)]
        );
        // Insert a word inside the first (plain) run.
        set_text(&mut tb, "Xin mời chào bạn\nHai");
        assert_eq!(
            tb.paragraphs[0].runs,
            vec![run("Xin mời ", false), run("chào bạn", true)]
        );
        // New paragraph in the middle, then delete everything.
        set_text(&mut tb, "Xin mời chào bạn\nMới\nHai");
        assert_eq!(tb.paragraphs.len(), 3);
        assert_eq!(body_text(&tb), "Xin mời chào bạn\nMới\nHai");
        set_text(&mut tb, "");
        assert_eq!(tb.paragraphs.len(), 1);
        assert_eq!(body_text(&tb), "");
    }

    #[test]
    fn line_breaks_and_fields() {
        let mut tb = body(vec![vec![
            run("a", false),
            TextRun::Break {
                props: RunProps::default(),
            },
            TextRun::Field {
                id: "{X}".into(),
                kind: Some("slidenum".into()),
                props: RunProps::default(),
                ppr: None,
                text: "3".into(),
            },
        ]]);
        assert_eq!(body_text(&tb), "a\u{b}3");
        set_text(&mut tb, "ab\u{b}3");
        assert_eq!(tb.paragraphs[0].runs[0], run("ab", false));
        assert!(matches!(tb.paragraphs[0].runs[1], TextRun::Break { .. }));
        assert!(matches!(tb.paragraphs[0].runs[2], TextRun::Field { .. }));
    }

    #[test]
    fn proofing_language_and_no_proof() {
        let mut tb = body(vec![vec![run("x", false)]]);
        let st = FormatState::default();
        let lang = |l: Option<&str>| TextFormat::Lang {
            lang: l.map(str::to_owned),
        };
        apply_format(&mut tb, &lang(None), &st, 18.0);
        let TextRun::Run { props, .. } = &tb.paragraphs[0].runs[0] else {
            panic!()
        };
        assert!(props.attrs.iter().any(|(k, v)| k == "noProof" && v == "1"));
        apply_format(&mut tb, &lang(Some("en-US")), &st, 18.0);
        let TextRun::Run { props, .. } = &tb.paragraphs[0].runs[0] else {
            panic!()
        };
        assert_eq!(props.lang.as_deref(), Some("en-US"));
        assert!(!props.attrs.iter().any(|(k, _)| k == "noProof"));
    }

    #[test]
    fn text_shadow_and_text_box_options() {
        let mut tb = body(vec![vec![run("x", false)]]);
        let st = FormatState::default();
        apply_format(&mut tb, &TextFormat::Shadow { value: None }, &st, 18.0);
        let TextRun::Run { props, .. } = &tb.paragraphs[0].runs[0] else {
            panic!()
        };
        assert!(has_shadow(props));
        let fx = &props.extra[0].xml;
        assert_eq!(fx.name, "a:effectLst");
        let sh = fx.elements().next().unwrap();
        assert_eq!(
            (sh.attr("dist"), sh.attr("dir"), sh.attr("blurRad")),
            (Some("38100"), Some("2700000"), Some("38100"))
        );
        let on = FormatState {
            shadow: true,
            ..FormatState::default()
        };
        apply_format(&mut tb, &TextFormat::Shadow { value: None }, &on, 18.0);
        let TextRun::Run { props, .. } = &tb.paragraphs[0].runs[0] else {
            panic!()
        };
        assert!(!has_shadow(props));
        let f = TextFormat::Body {
            anchor: Some("ctr".into()),
            vert: Some("vert".into()),
            columns: Some(3),
        };
        apply_format(&mut tb, &f, &st, 18.0);
        assert_eq!(tb.body_pr.anchor.as_deref(), Some("ctr"));
        assert_eq!(tb.body_pr.vert.as_deref(), Some("vert"));
        assert_eq!(
            (tb.body_pr.num_col, tb.body_pr.spc_col),
            (Some(3), Some(91_440))
        );
        let f = TextFormat::Body {
            anchor: None,
            vert: Some("horz".into()),
            columns: Some(1),
        };
        apply_format(&mut tb, &f, &st, 18.0);
        assert_eq!(
            (tb.body_pr.vert.as_deref(), tb.body_pr.num_col),
            (None, None)
        );
    }

    #[test]
    fn font_size_steps_like_the_reference() {
        // Measured: Increase Font Size from 18, Decrease from 18, and single steps.
        let mut s = 18.0;
        let ups: Vec<f64> = (0..22)
            .map(|_| {
                s = font_size_step(s, true);
                s
            })
            .collect();
        assert_eq!(
            ups,
            [
                20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 54.0, 60.0, 66.0, 72.0, 80.0, 88.0,
                96.0, 115.0, 138.0, 166.0, 199.0, 239.0, 287.0, 344.0
            ]
        );
        let mut s = 18.0;
        let downs: Vec<f64> = (0..14)
            .map(|_| {
                s = font_size_step(s, false);
                s
            })
            .collect();
        assert_eq!(
            downs,
            [16.0, 14.0, 12.0, 11.0, 10.5, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0]
        );
        for (from, up, down) in [
            (11.0, 12.0, 10.5),
            (13.0, 14.0, 12.0),
            (25.0, 28.0, 24.0),
            (57.0, 60.0, 54.0),
            (100.0, 120.0, 96.0),
        ] {
            assert_eq!(font_size_step(from, true), up, "{from} up");
            assert_eq!(font_size_step(from, false), down, "{from} down");
        }
        // Each run steps from its own size (reference: 12 / 30 → 14 / 32).
        let mut tb = body(vec![vec![run("a", false), run("b", false)]]);
        if let TextRun::Run { props, .. } = &mut tb.paragraphs[0].runs[0] {
            props.sz = Some(1200);
        }
        if let TextRun::Run { props, .. } = &mut tb.paragraphs[0].runs[1] {
            props.sz = Some(3000);
        }
        let st = FormatState::default();
        apply_format(&mut tb, &TextFormat::SizeStep { up: true }, &st, 18.0);
        let sizes: Vec<Option<i32>> = tb.paragraphs[0]
            .runs
            .iter()
            .map(|r| match r {
                TextRun::Run { props, .. } => props.sz,
                _ => None,
            })
            .collect();
        assert_eq!(sizes, [Some(1400), Some(3200)]);
    }

    #[test]
    fn formatting_toggles_and_bullets() {
        let mut tb = body(vec![vec![run("x", false)]]);
        let st = FormatState::default();
        apply_format(&mut tb, &TextFormat::Bold { value: None }, &st, 18.0);
        assert_eq!(tb.paragraphs[0].runs, vec![run("x", true)]);
        apply_format(&mut tb, &TextFormat::SizeBy { points: 2.0 }, &st, 18.0);
        let TextRun::Run { props, .. } = &tb.paragraphs[0].runs[0] else {
            panic!()
        };
        assert_eq!(props.sz, Some(2000));
        apply_format(&mut tb, &TextFormat::Bullets { value: None }, &st, 18.0);
        let pp = tb.paragraphs[0].props.as_ref().unwrap();
        assert_eq!(pp.bullet, Some(Bullet::Char("•".into())));
        apply_format(
            &mut tb,
            &TextFormat::Align {
                align: Align::Center,
            },
            &st,
            18.0,
        );
        assert_eq!(
            tb.paragraphs[0].props.as_ref().unwrap().algn.as_deref(),
            Some("ctr")
        );
        assert_eq!(parse_hex("#FF0000"), Some(0x00FF_0000));
    }
}
