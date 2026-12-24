//! Conditional formats of `.ods` files: §18.3.1.10 `cfRule` ↔ LibreOffice's `calcext` rules
//! ([`bo_odf::CondFormat`]), which have the colour scales, data bars and icon sets ODF's style
//! maps lack. A file with these rules is read from them alone, as LibreOffice does, so every
//! rule is written here, next to the maps for applications that only know those.

use super::{ods_hex, of_expr, split_args};
use bo_model::sheet::{
    CellRange, CellRef, CfRule, Cfvo, ColorScale, ConditionalFormat, DataBar, DataBarX14, IconSet,
    SheetColor, Workbook, Worksheet,
};
use bo_odf::{CondBar, CondEntry, CondFormat, CondRule};

/// §18.18.13 ST_CfvoType ↔ `calcext:type`.
const ENTRY_KINDS: &[(&str, &str)] = &[
    ("min", "minimum"),
    ("max", "maximum"),
    ("autoMin", "auto-minimum"),
    ("autoMax", "auto-maximum"),
    ("num", "number"),
    ("percent", "percent"),
    ("percentile", "percentile"),
    ("formula", "formula"),
];

/// §18.18.15 ST_ConditionalFormattingOperator ↔ comparison; the longer signs first.
const SIGNS: &[(&str, &str)] = &[
    ("greaterThanOrEqual", ">="),
    ("lessThanOrEqual", "<="),
    ("notEqual", "!="),
    ("equal", "="),
    ("greaterThan", ">"),
    ("lessThan", "<"),
];

/// Text rules (§18.18.12 ST_CfType) ↔ function, with the formula they are stored with.
const TEXTS: &[(&str, &str, &str)] = &[
    ("containsText", "contains-text", "NOT(ISERROR(SEARCH(#,@)))"),
    (
        "notContainsText",
        "not-contains-text",
        "ISERROR(SEARCH(#,@))",
    ),
    ("beginsWith", "begins-with", "LEFT(@,LEN(#))=#"),
    ("endsWith", "ends-with", "RIGHT(@,LEN(#))=#"),
];

/// §18.18.82 ST_TimePeriod ↔ `calcext:date`, with the formula of the rule. The years at the end
/// are formula rules.
const DATES: &[(&str, &str, &str)] = &[
    ("today", "today", "FLOOR(@,1)=TODAY()"),
    ("yesterday", "yesterday", "FLOOR(@,1)=TODAY()-1"),
    ("tomorrow", "tomorrow", "FLOOR(@,1)=TODAY()+1"),
    (
        "last7Days",
        "last-7-days",
        "AND(TODAY()-FLOOR(@,1)<=6,FLOOR(@,1)<=TODAY())",
    ),
    (
        "lastWeek",
        "last-week",
        "AND(TODAY()-ROUNDDOWN(@,0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN(@,0)<(WEEKDAY(TODAY())+7))",
    ),
    (
        "thisWeek",
        "this-week",
        "AND(TODAY()-ROUNDDOWN(@,0)<=WEEKDAY(TODAY())-1,ROUNDDOWN(@,0)-TODAY()<=7-WEEKDAY(TODAY()))",
    ),
    (
        "nextWeek",
        "next-week",
        "AND(ROUNDDOWN(@,0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN(@,0)-TODAY()<(15-WEEKDAY(TODAY())))",
    ),
    (
        "lastMonth",
        "last-month",
        "AND(MONTH(@)=MONTH(EDATE(TODAY(),0-1)),YEAR(@)=YEAR(EDATE(TODAY(),0-1)))",
    ),
    (
        "thisMonth",
        "this-month",
        "AND(MONTH(@)=MONTH(TODAY()),YEAR(@)=YEAR(TODAY()))",
    ),
    (
        "nextMonth",
        "next-month",
        "AND(MONTH(@)=MONTH(EDATE(TODAY(),0+1)),YEAR(@)=YEAR(EDATE(TODAY(),0+1)))",
    ),
    ("", "last-year", "YEAR(@)=YEAR(TODAY())-1"),
    ("", "this-year", "YEAR(@)=YEAR(TODAY())"),
    ("", "next-year", "YEAR(@)=YEAR(TODAY())+1"),
];

/// Icon sets of LibreOffice alone, shown with the closest of ours.
const OTHER_ICONS: &[(&str, &str)] = &[("3Smilies", "3Signs"), ("3ColorSmilies", "3Signs")];

fn attr<'a>(r: &'a CfRule, name: &str) -> Option<&'a str> {
    (r.attrs.iter())
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn is_on(r: &CfRule, name: &str) -> bool {
    matches!(attr(r, name), Some("1" | "true"))
}

fn literal(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn entry_to_ods(c: &Cfvo) -> Option<CondEntry> {
    let (_, kind) = ENTRY_KINDS.iter().find(|(k, _)| *k == c.kind)?;
    let value = c.val.as_deref().unwrap_or("0").trim();
    // A number may be given by a formula (§18.3.1.11 `val`).
    let number = value.parse::<f64>().is_ok();
    let fixed = kind.contains("minimum") || kind.contains("maximum");
    Some(CondEntry {
        kind: if number || fixed { *kind } else { "formula" }.to_owned(),
        value: if fixed {
            "0".to_owned()
        } else if number && *kind != "formula" {
            value.to_owned()
        } else {
            of_expr(value)
        },
    })
}

/// The condition of a rule that applies a cell style.
fn condition_to_ods(r: &CfRule) -> Option<String> {
    let f = |i: usize| r.formulas.get(i).map(|x| of_expr(x));
    Some(match r.kind.as_str() {
        "cellIs" => {
            let a = f(0)?;
            match r.operator.as_deref().unwrap_or("between") {
                "between" => format!("between({a},{})", f(1)?),
                "notBetween" => format!("not-between({a},{})", f(1)?),
                op => format!("{}{a}", SIGNS.iter().find(|(o, _)| *o == op)?.1),
            }
        }
        "duplicateValues" => "duplicate".into(),
        "uniqueValues" => "unique".into(),
        "containsErrors" => "is-error".into(),
        "notContainsErrors" => "is-no-error".into(),
        "top10" => {
            let side = if is_on(r, "bottom") { "bottom" } else { "top" };
            let unit = if is_on(r, "percent") {
                "percent"
            } else {
                "elements"
            };
            let rank = attr(r, "rank").and_then(|v| v.trim().parse::<u32>().ok());
            format!("{side}-{unit}({})", rank.unwrap_or(10))
        }
        "aboveAverage" => {
            // §18.3.1.10 stdDev: so many standard deviations away; there is no such rule.
            if attr(r, "stdDev").is_some_and(|v| v != "0") {
                return None;
            }
            let side = if matches!(attr(r, "aboveAverage"), Some("0" | "false")) {
                "below"
            } else {
                "above"
            };
            let equal = if is_on(r, "equalAverage") {
                "-equal"
            } else {
                ""
            };
            format!("{side}{equal}-average")
        }
        kind => match (TEXTS.iter().find(|t| t.0 == kind), &r.text) {
            (Some((_, name, _)), Some(t)) => format!("{name}({})", literal(t)),
            _ => format!("formula-is({})", f(0)?),
        },
    })
}

fn rule_to_ods(
    wb: &Workbook,
    r: &CfRule,
    base: &str,
    style: &mut dyn FnMut(u32) -> Option<String>,
) -> Option<CondRule> {
    let hex = |c: &Option<SheetColor>| c.as_ref().and_then(|c| ods_hex(wb, c));
    Some(match r.kind.as_str() {
        "colorScale" => {
            let cs = r.color_scale.as_ref()?;
            let list: Option<Vec<_>> = (cs.cfvos.iter().zip(&cs.colors))
                .map(|(v, c)| Some((entry_to_ods(v)?, ods_hex(wb, c)?)))
                .collect();
            CondRule::ColorScale(list.filter(|l| l.len() >= 2)?)
        }
        "dataBar" => {
            let d = r.data_bar.as_ref()?;
            let x = d.x14.clone().unwrap_or_default();
            let cfvos = if x.cfvos.len() == 2 {
                &x.cfvos
            } else {
                &d.cfvos
            };
            let color = hex(&x.fill_color).or_else(|| hex(&d.color))?;
            let entries: Option<Vec<_>> = cfvos.iter().map(entry_to_ods).collect();
            CondRule::DataBar(CondBar {
                negative: if x.negative_same_color || d.x14.is_none() {
                    Some(color.clone())
                } else {
                    hex(&x.negative_fill_color)
                },
                color,
                axis: hex(&x.axis_color),
                axis_position: x
                    .axis_position
                    .clone()
                    .filter(|p| p != "automatic")
                    // Bars of the 2006 schema have no axis.
                    .or_else(|| d.x14.is_none().then(|| "none".to_owned())),
                // §18.3.1.28: 10 and 90 by default.
                min_length: Some(x.min_length.or(d.min_length).unwrap_or(10)),
                max_length: Some(x.max_length.or(d.max_length).unwrap_or(90)),
                gradient: x.gradient != Some(false),
                show_value: d.show_value != Some(false),
                entries: entries.filter(|e| e.len() == 2)?,
            })
        }
        "iconSet" => {
            let i = r.icon_set.as_ref()?;
            let entries: Option<Vec<_>> = i.cfvos.iter().map(entry_to_ods).collect();
            CondRule::IconSet {
                set: (i.icon_set.clone()).unwrap_or_else(|| "3TrafficLights1".into()),
                show_value: i.show_value != Some(false),
                entries: entries?,
            }
        }
        kind => {
            let date = (kind == "timePeriod")
                .then(|| attr(r, "timePeriod"))
                .flatten()
                .and_then(|p| DATES.iter().find(|d| d.0 == p));
            let value = condition_to_ods(r);
            if date.is_none() && value.is_none() {
                return None;
            }
            let style = style(r.dxf_id?)?;
            match date {
                Some((_, date, _)) => CondRule::DateIs {
                    date: (*date).to_owned(),
                    style,
                },
                None => CondRule::Condition {
                    value: value?,
                    style,
                    base: Some(base.to_owned()),
                },
            }
        }
    })
}

/// The conditional formats of `ws`; `style` names the common style of a `dxf`.
pub(super) fn formats_to_ods(
    wb: &Workbook,
    ws: &Worksheet,
    style: &mut dyn FnMut(u32) -> Option<String>,
) -> Vec<CondFormat> {
    let mut out = Vec::new();
    for block in ws.conditional_formats.iter().filter(|b| !b.pivot) {
        let Some(first) = block.sqref.first() else {
            continue;
        };
        let base = format!("'{}'.{}", ws.name.replace('\'', "''"), first.first);
        let mut rules: Vec<&CfRule> = block.rules.iter().collect();
        rules.sort_by_key(|r| r.priority);
        let rules: Vec<_> = (rules.into_iter())
            .filter_map(|r| rule_to_ods(wb, r, &base, style))
            .collect();
        if !rules.is_empty() {
            let areas: Vec<String> = (block.sqref.iter())
                .map(|r| bo_odf::a1_to_odf_ranges(&r.to_string(), &ws.name))
                .collect();
            out.push(CondFormat {
                ranges: areas.join(" "),
                rules,
            });
        }
    }
    out
}

fn formula(e: &str) -> Option<String> {
    let e = e.trim();
    let e = e.strip_prefix("of:").unwrap_or(e);
    bo_odf::from_openformula(&format!("of:={}", e.trim_start_matches('=')))
}

fn entry_from_ods(e: &CondEntry) -> Option<Cfvo> {
    let (kind, _) = ENTRY_KINDS.iter().find(|(_, k)| *k == e.kind)?;
    Some(Cfvo {
        kind: (*kind).to_owned(),
        val: match *kind {
            "min" | "max" | "autoMin" | "autoMax" => None,
            "formula" => Some(formula(&e.value)?),
            _ => Some(e.value.clone()),
        },
        gte: None,
    })
}

/// `calcext:value` → a rule without its style.
fn condition_from_ods(value: &str, at: &str) -> Option<CfRule> {
    let v = value.trim();
    let mut r = CfRule::default();
    let average = |r: &mut CfRule, above: bool, equal: bool| {
        r.kind = "aboveAverage".into();
        if !above {
            r.attrs.push(("aboveAverage".into(), "0".into()));
        }
        if equal {
            r.attrs.push(("equalAverage".into(), "1".into()));
        }
    };
    match v {
        "duplicate" => r.kind = "duplicateValues".into(),
        "unique" => r.kind = "uniqueValues".into(),
        "above-average" => average(&mut r, true, false),
        "below-average" => average(&mut r, false, false),
        "above-equal-average" => average(&mut r, true, true),
        "below-equal-average" => average(&mut r, false, true),
        "is-error" => {
            r.kind = "containsErrors".into();
            r.formulas.push(format!("ISERROR({at})"));
        }
        "is-no-error" => {
            r.kind = "notContainsErrors".into();
            r.formulas.push(format!("NOT(ISERROR({at}))"));
        }
        _ => {
            if let Some((op, rest)) =
                (SIGNS.iter()).find_map(|(op, sign)| Some((op, v.strip_prefix(sign)?)))
            {
                r.kind = "cellIs".into();
                r.operator = Some((*op).to_owned());
                r.formulas.push(formula(rest)?);
                return Some(r);
            }
            let (name, inner) = v.strip_suffix(')')?.split_once('(')?;
            if let Some((kind, _, stored)) = TEXTS.iter().find(|t| t.1 == name) {
                let text = formula(inner)?;
                r.kind = (*kind).to_owned();
                r.operator = Some(
                    match *kind {
                        "notContainsText" => "notContains",
                        k => k,
                    }
                    .to_owned(),
                );
                r.text = (text.strip_prefix('"').and_then(|t| t.strip_suffix('"')))
                    .map(|t| t.replace("\"\"", "\""));
                r.formulas.push(fill(stored, at, &text));
                return Some(r);
            }
            match name {
                "between" | "not-between" => {
                    let args = split_args(inner);
                    let [a, b] = args.as_slice() else {
                        return None;
                    };
                    r.kind = "cellIs".into();
                    let op = if name == "between" {
                        "between"
                    } else {
                        "notBetween"
                    };
                    r.operator = Some(op.to_owned());
                    r.formulas = vec![formula(a)?, formula(b)?];
                }
                "formula-is" => {
                    r.kind = "expression".into();
                    r.formulas.push(formula(inner)?);
                }
                "top-elements" | "bottom-elements" | "top-percent" | "bottom-percent" => {
                    r.kind = "top10".into();
                    let rank = inner.trim().parse::<u32>().ok()?;
                    if name.ends_with("percent") {
                        r.attrs.push(("percent".into(), "1".into()));
                    }
                    if name.starts_with("bottom") {
                        r.attrs.push(("bottom".into(), "1".into()));
                    }
                    r.attrs.push(("rank".into(), rank.max(1).to_string()));
                }
                _ => return None,
            }
        }
    }
    Some(r)
}

/// A stored formula for the cell `at` and the text `text`.
fn fill(stored: &str, at: &str, text: &str) -> String {
    // The text last: it may hold the other sign.
    stored.replace('@', at).replace('#', text)
}

fn bar_from_ods(b: &CondBar) -> Option<DataBar> {
    let rgb = |h: &String| SheetColor {
        rgb: Some(format!("FF{h}")),
        ..SheetColor::default()
    };
    let cfvos: Option<Vec<Cfvo>> = b.entries.iter().map(entry_from_ods).collect();
    let cfvos = cfvos?;
    // §18.18.13: the 2006 schema has no autoMin / autoMax.
    let legacy = |c: &Cfvo| Cfvo {
        kind: match c.kind.as_str() {
            "autoMin" => "min".into(),
            "autoMax" => "max".into(),
            k => k.to_owned(),
        },
        ..c.clone()
    };
    Some(DataBar {
        cfvos: cfvos.iter().map(legacy).collect(),
        color: Some(rgb(&b.color)),
        min_length: None,
        max_length: None,
        show_value: (!b.show_value).then_some(false),
        x14: Some(DataBarX14 {
            min_length: Some(b.min_length.unwrap_or(0).min(100)),
            max_length: Some(b.max_length.unwrap_or(100).min(100)),
            gradient: (!b.gradient).then_some(false),
            negative_same_color: b.negative.as_ref() == Some(&b.color),
            axis_position: (b.axis_position.clone())
                .filter(|p| matches!(p.as_str(), "middle" | "none")),
            cfvos,
            fill_color: Some(rgb(&b.color)),
            negative_fill_color: (b.negative.as_ref()).filter(|n| **n != b.color).map(rgb),
            axis_color: b.axis.as_ref().map(rgb),
            ..DataBarX14::default()
        }),
    })
}

/// The rules of `formats` → conditional formats of `ws`; `dxf` gives the format of a common
/// style.
pub(super) fn formats_from_ods(
    formats: &[CondFormat],
    ws: &mut Worksheet,
    dxf: &mut dyn FnMut(&str) -> Option<u32>,
) {
    let mut priority = 0;
    for f in formats {
        let sqref: Vec<CellRange> = bo_odf::odf_ranges(&f.ranges)
            .iter()
            .filter_map(|(_, r)| CellRange::parse(&r.replace('$', "")))
            .collect();
        let Some(first) = sqref.first().map(|r| r.first) else {
            continue;
        };
        let mut rules = Vec::new();
        for rule in &f.rules {
            // Text and date rules count from the first cell of the range.
            let at = first.to_string();
            let made =
                match rule {
                    CondRule::Condition { value, style, .. } => condition_from_ods(value, &at)
                        .and_then(|r| {
                            Some(CfRule {
                                dxf_id: Some(dxf(style)?),
                                ..r
                            })
                        }),
                    CondRule::DateIs { date, style } => (DATES.iter())
                        .find(|d| d.1 == date)
                        .and_then(|(period, _, stored)| {
                            Some(CfRule {
                                kind: if period.is_empty() {
                                    "expression"
                                } else {
                                    "timePeriod"
                                }
                                .into(),
                                dxf_id: Some(dxf(style)?),
                                formulas: vec![fill(stored, &at, "")],
                                attrs: (!period.is_empty())
                                    .then(|| ("timePeriod".to_owned(), (*period).to_owned()))
                                    .into_iter()
                                    .collect(),
                                ..CfRule::default()
                            })
                        }),
                    CondRule::ColorScale(list) => {
                        let cfvos: Option<Vec<_>> =
                            list.iter().map(|(e, _)| entry_from_ods(e)).collect();
                        cfvos.map(|cfvos| CfRule {
                            kind: "colorScale".into(),
                            color_scale: Some(ColorScale {
                                cfvos,
                                colors: (list.iter())
                                    .map(|(_, c)| SheetColor {
                                        rgb: Some(format!("FF{c}")),
                                        ..SheetColor::default()
                                    })
                                    .collect(),
                            }),
                            ..CfRule::default()
                        })
                    }
                    CondRule::DataBar(b) => bar_from_ods(b).map(|d| CfRule {
                        kind: "dataBar".into(),
                        data_bar: Some(d),
                        ..CfRule::default()
                    }),
                    CondRule::IconSet {
                        set,
                        show_value,
                        entries,
                    } => {
                        let set = (OTHER_ICONS.iter().find(|(o, _)| o == set))
                            .map_or(set.as_str(), |(_, ours)| ours);
                        let cfvos: Option<Vec<_>> = entries.iter().map(entry_from_ods).collect();
                        cfvos
                            .filter(|c| c.len() == bo_sheet::icons::icon_count(set))
                            .map(|cfvos| CfRule {
                                kind: "iconSet".into(),
                                icon_set: Some(IconSet {
                                    icon_set: Some(set.to_owned()),
                                    cfvos,
                                    show_value: (!show_value).then_some(false),
                                    ..IconSet::default()
                                }),
                                ..CfRule::default()
                            })
                    }
                };
            if let Some(r) = made {
                rules.push(r);
            }
        }
        // Of the rules with a style only the first that holds applies.
        let styled = rules.iter().filter(|r| r.dxf_id.is_some()).count();
        for r in &mut rules {
            priority += 1;
            r.priority = priority;
            r.stop_if_true = styled > 1 && styled == f.rules.len() && r.dxf_id.is_some();
        }
        // Relative references count from the base cell: it is the first cell of the ranges.
        let base = f.rules.iter().find_map(|r| match r {
            CondRule::Condition { base, .. } => base.as_deref(),
            _ => None,
        });
        let base = base
            .and_then(|b| bo_odf::odf_ranges(b).into_iter().next())
            .and_then(|(_, r)| CellRef::parse(&r.replace('$', "")));
        let relative = rules
            .iter()
            .any(|r| matches!(r.kind.as_str(), "cellIs" | "expression"));
        let mut sqref = sqref;
        if let Some(base) = base.filter(|b| relative && *b != first) {
            if sqref.iter().any(|r| r.contains(base)) {
                sqref.insert(0, CellRange::single(base));
            }
        }
        if !rules.is_empty() {
            ws.conditional_formats.push(ConditionalFormat {
                sqref,
                rules,
                ..ConditionalFormat::default()
            });
        }
    }
}
