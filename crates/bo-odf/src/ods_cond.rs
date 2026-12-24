//! Conditional formats of a table as LibreOffice writes them next to ODF's style maps: the
//! `calcext:conditional-formats` extension of its published schema (OpenDocument 1.4 + LibreOffice).
//! ODF 1.3 itself has no colour scales, data bars or icon sets.

use crate::dom::{escape, Element};
use crate::ns::CALCEXT;

/// Formats, rules and entries read from one table at most.
const MAX_FORMATS: usize = 10_000;
const MAX_RULES: usize = 100;
const MAX_ENTRIES: usize = 16;

/// One `calcext:conditional-format`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CondFormat {
    /// `calcext:target-range-address`: ODF address list.
    pub ranges: String,
    /// Its rules, the first one first.
    pub rules: Vec<CondRule>,
}

/// A rule of a [`CondFormat`].
#[derive(Debug, Clone, PartialEq)]
pub enum CondRule {
    /// `calcext:condition`.
    Condition {
        /// `calcext:value`: `>5`, `between(1,2)`, `formula-is(…)`, `duplicate`, ….
        value: String,
        /// `calcext:apply-style-name`: a common cell style.
        style: String,
        /// `calcext:base-cell-address`: what relative references count from.
        base: Option<String>,
    },
    /// `calcext:date-is`.
    DateIs {
        /// `calcext:date`: `today`, `last-7-days`, `this-month`, ….
        date: String,
        /// `calcext:style`.
        style: String,
    },
    /// `calcext:color-scale`: two or three thresholds with their colours (`RRGGBB`).
    ColorScale(Vec<(CondEntry, String)>),
    /// `calcext:data-bar`.
    DataBar(CondBar),
    /// `calcext:icon-set`.
    IconSet {
        /// `calcext:icon-set-type`: `3Arrows`, ….
        set: String,
        /// `calcext:show-value`.
        show_value: bool,
        /// One threshold per icon.
        entries: Vec<CondEntry>,
    },
}

/// A threshold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CondEntry {
    /// `calcext:type`: `minimum`, `maximum`, `auto-minimum`, `auto-maximum`, `number`, `percent`,
    /// `percentile`, `formula`.
    pub kind: String,
    /// `calcext:value`.
    pub value: String,
}

/// `calcext:data-bar`. Colours are `RRGGBB`.
#[derive(Debug, Clone, PartialEq)]
pub struct CondBar {
    /// `calcext:positive-color`.
    pub color: String,
    /// `calcext:negative-color`.
    pub negative: Option<String>,
    /// `calcext:axis-color`.
    pub axis: Option<String>,
    /// `calcext:axis-position`: `middle`, `none`; `None` = automatic.
    pub axis_position: Option<String>,
    /// `calcext:min-length` in percent of the cell.
    pub min_length: Option<u32>,
    /// `calcext:max-length` in percent of the cell.
    pub max_length: Option<u32>,
    /// `calcext:gradient`.
    pub gradient: bool,
    /// `calcext:show-value`.
    pub show_value: bool,
    /// Lowest and highest threshold.
    pub entries: Vec<CondEntry>,
}

fn attr(out: &mut String, name: &str, value: &str) {
    out.push_str(&format!(r#" calcext:{name}="{}""#, escape(value)));
}

fn write_entry(out: &mut String, element: &str, e: &CondEntry, color: Option<&str>) {
    out.push_str(&format!("<calcext:{element}"));
    attr(
        out,
        "value",
        if e.value.is_empty() { "0" } else { &e.value },
    );
    attr(out, "type", &e.kind);
    if let Some(c) = color {
        attr(out, "color", &format!("#{c}"));
    }
    out.push_str("/>");
}

fn write_rule(out: &mut String, r: &CondRule) {
    match r {
        CondRule::Condition { value, style, base } => {
            out.push_str("<calcext:condition");
            attr(out, "apply-style-name", style);
            attr(out, "value", value);
            if let Some(b) = base {
                attr(out, "base-cell-address", b);
            }
            out.push_str("/>");
        }
        CondRule::DateIs { date, style } => {
            out.push_str("<calcext:date-is");
            attr(out, "style", style);
            attr(out, "date", date);
            out.push_str("/>");
        }
        CondRule::ColorScale(entries) => {
            out.push_str("<calcext:color-scale>");
            for (e, c) in entries {
                write_entry(out, "color-scale-entry", e, Some(c));
            }
            out.push_str("</calcext:color-scale>");
        }
        CondRule::DataBar(b) => {
            out.push_str("<calcext:data-bar");
            if let Some(v) = b.min_length {
                attr(out, "min-length", &v.to_string());
            }
            attr(out, "max-length", &b.max_length.unwrap_or(100).to_string());
            for (name, color) in [
                ("negative-color", b.negative.as_ref()),
                ("positive-color", Some(&b.color)),
                ("axis-color", b.axis.as_ref()),
            ] {
                if let Some(c) = color {
                    attr(out, name, &format!("#{c}"));
                }
            }
            if let Some(p) = &b.axis_position {
                attr(out, "axis-position", p);
            }
            if !b.gradient {
                attr(out, "gradient", "false");
            }
            if !b.show_value {
                attr(out, "show-value", "false");
            }
            out.push('>');
            for e in &b.entries {
                write_entry(out, "formatting-entry", e, None);
            }
            out.push_str("</calcext:data-bar>");
        }
        CondRule::IconSet {
            set,
            show_value,
            entries,
        } => {
            out.push_str("<calcext:icon-set");
            attr(out, "icon-set-type", set);
            if !show_value {
                attr(out, "show-value", "false");
            }
            out.push('>');
            for e in entries {
                write_entry(out, "formatting-entry", e, None);
            }
            out.push_str("</calcext:icon-set>");
        }
    }
}

/// `calcext:conditional-formats` at the end of a table.
pub(crate) fn write_formats(out: &mut String, formats: &[CondFormat]) {
    let mut formats = formats.iter().filter(|f| !f.rules.is_empty()).peekable();
    if formats.peek().is_none() {
        return;
    }
    out.push_str("<calcext:conditional-formats>");
    for f in formats {
        out.push_str("<calcext:conditional-format");
        attr(out, "target-range-address", &f.ranges);
        out.push('>');
        for r in &f.rules {
            write_rule(out, r);
        }
        out.push_str("</calcext:conditional-format>");
    }
    out.push_str("</calcext:conditional-formats>");
}

fn text(e: &Element, name: &str) -> Option<String> {
    e.attr(CALCEXT, name).map(|v| v.trim().to_owned())
}

fn color(e: &Element, name: &str) -> Option<String> {
    let v = text(e, name)?;
    let h = v.strip_prefix('#')?;
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

fn read_entry(e: &Element) -> CondEntry {
    CondEntry {
        kind: text(e, "type").unwrap_or_else(|| "number".into()),
        value: text(e, "value").unwrap_or_default(),
    }
}

fn read_entries(e: &Element) -> Vec<CondEntry> {
    e.children_named(CALCEXT, "formatting-entry")
        .take(MAX_ENTRIES)
        .map(read_entry)
        .collect()
}

fn read_rule(e: &Element) -> Option<CondRule> {
    if e.ns != CALCEXT {
        return None;
    }
    let shown = |name: &str| text(e, name).as_deref() != Some("false");
    let percent = |name: &str| text(e, name).and_then(|v| v.parse().ok());
    Some(match e.name.as_str() {
        "condition" => CondRule::Condition {
            value: text(e, "value")?,
            style: text(e, "apply-style-name").unwrap_or_default(),
            base: text(e, "base-cell-address"),
        },
        "date-is" => CondRule::DateIs {
            date: text(e, "date")?,
            style: text(e, "style").unwrap_or_default(),
        },
        "color-scale" => {
            let entries: Vec<_> = e
                .children_named(CALCEXT, "color-scale-entry")
                .take(3)
                .filter_map(|c| Some((read_entry(c), color(c, "color")?)))
                .collect();
            if entries.len() < 2 {
                return None;
            }
            CondRule::ColorScale(entries)
        }
        "data-bar" => {
            let entries = read_entries(e);
            if entries.len() != 2 {
                return None;
            }
            CondRule::DataBar(CondBar {
                color: color(e, "positive-color")?,
                negative: color(e, "negative-color"),
                axis: color(e, "axis-color"),
                axis_position: text(e, "axis-position"),
                min_length: percent("min-length"),
                max_length: percent("max-length"),
                gradient: shown("gradient"),
                show_value: shown("show-value"),
                entries,
            })
        }
        "icon-set" => {
            let entries = read_entries(e);
            if entries.len() < 3 {
                return None;
            }
            CondRule::IconSet {
                set: text(e, "icon-set-type")?,
                show_value: shown("show-value"),
                entries,
            }
        }
        _ => return None,
    })
}

/// The conditional formats of a `table:table`.
pub(crate) fn read_formats(table: &Element) -> Vec<CondFormat> {
    let Some(list) = table.child(CALCEXT, "conditional-formats") else {
        return Vec::new();
    };
    list.children_named(CALCEXT, "conditional-format")
        .take(MAX_FORMATS)
        .filter_map(|f| {
            let rules: Vec<_> = f.elements().take(MAX_RULES).filter_map(read_rule).collect();
            (!rules.is_empty()).then_some(CondFormat {
                ranges: text(f, "target-range-address")?,
                rules,
            })
        })
        .collect()
}
