//! Data validation of spreadsheet cells: ODF 1.3 Part 3, §9.4.5 `table:content-validation`
//! (conditions in OpenFormula, §19.618 `table:condition`), with the rule kinds and operators of
//! ECMA-376 Part 1, §18.3.1.32 `dataValidation`.

use crate::dom::{escape, Element};
use crate::ns::TABLE;
use crate::ods::{paragraphs_text, write_text};

/// A validation message (§9.4.6 `table:help-message`, §9.4.7 `table:error-message`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationMessage {
    /// `table:title`.
    pub title: String,
    /// Paragraphs joined by `\n`.
    pub text: String,
    /// `table:display`.
    pub display: bool,
    /// Error messages: `stop`, `warning` or `information`.
    pub kind: String,
}

/// One validation rule.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContentValidation {
    /// `table:name`, named by the cells' `table:content-validation-name`.
    pub name: String,
    /// §18.18.21 kind: `any`, `whole`, `decimal`, `list`, `date`, `time`, `textLength`, `custom`.
    pub kind: String,
    /// §18.18.20 operator: `between`, `notBetween`, `equal`, `notEqual`, `greaterThan`,
    /// `lessThan`, `greaterThanOrEqual`, `lessThanOrEqual`.
    pub operator: String,
    /// First value or list source as an OpenFormula expression (no `of:=`), e.g. `10` or
    /// `[.$A$1:.$A$5]`; the formula of a `custom` rule.
    pub formula1: Option<String>,
    /// Second value (`between` / `notBetween`).
    pub formula2: Option<String>,
    /// Values of a list given in the rule itself.
    pub list_items: Vec<String>,
    /// `table:allow-empty-cell`.
    pub allow_empty: bool,
    /// `table:display-list` other than `none`: the in-cell list is shown.
    pub show_list: bool,
    /// `table:base-cell-address` (relative references in the formulas start there).
    pub base: Option<String>,
    /// Input message.
    pub help: Option<ValidationMessage>,
    /// Error alert.
    pub error: Option<ValidationMessage>,
}

/// Cells using a rule: a rectangle of `rows` × `cols` from (`row`, `col`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValidationArea {
    /// 0-based top row.
    pub row: u32,
    /// 0-based left column.
    pub col: u32,
    /// Rows (≥ 1).
    pub rows: u32,
    /// Columns (≥ 1).
    pub cols: u32,
    /// The [`ContentValidation::name`].
    pub name: String,
}

const OPS: [(&str, &str); 6] = [
    ("equal", "="),
    ("notEqual", "!="),
    ("greaterThanOrEqual", ">="),
    ("lessThanOrEqual", "<="),
    ("greaterThan", ">"),
    ("lessThan", "<"),
];

/// The comparison part: `cell-content-is-between(a;b)` or `cell-content()>=a`.
fn comparison(v: &ContentValidation, subject: &str, between: &str) -> Option<String> {
    let a = v.formula1.as_deref()?;
    Some(match v.operator.as_str() {
        "notBetween" => format!(
            "{between}-is-not-between({a};{})",
            v.formula2.as_deref().unwrap_or(a)
        ),
        op => match OPS.iter().find(|(n, _)| *n == op) {
            Some((_, sym)) => format!("{subject}(){sym}{a}"),
            None => format!(
                "{between}-is-between({a};{})",
                v.formula2.as_deref().unwrap_or(a)
            ),
        },
    })
}

/// §19.618 `table:condition` of a rule, or `None` for one with no condition.
pub(crate) fn condition(v: &ContentValidation) -> Option<String> {
    let body = match v.kind.as_str() {
        "list" => {
            let items = if v.list_items.is_empty() {
                v.formula1.clone()?
            } else {
                v.list_items
                    .iter()
                    .map(|i| format!("\"{}\"", i.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(";")
            };
            format!("cell-content-is-in-list({items})")
        }
        "custom" => format!("is-true-formula({})", v.formula1.as_deref()?),
        "textLength" => comparison(v, "cell-content-text-length", "cell-content-text-length")?,
        k => {
            let test = match k {
                "whole" => "cell-content-is-whole-number()",
                "decimal" => "cell-content-is-decimal-number()",
                "date" => "cell-content-is-date()",
                "time" => "cell-content-is-time()",
                _ => return None,
            };
            format!(
                "{test} and {}",
                comparison(v, "cell-content", "cell-content")?
            )
        }
    };
    Some(format!("of:{body}"))
}

/// The arguments of `name(…)` at the start of `s`, split at top-level `;`, and the rest.
fn call<'a>(s: &'a str, name: &str) -> Option<(Vec<String>, &'a str)> {
    let rest = s.strip_prefix(name)?.strip_prefix('(')?;
    let (mut depth, mut quoted) = (0i32, false);
    let mut args = Vec::new();
    let mut cur = String::new();
    for (i, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' if !quoted => depth += 1,
            ')' if !quoted && depth == 0 => {
                if !cur.trim().is_empty() || !args.is_empty() {
                    args.push(cur.trim().to_owned());
                }
                return Some((args, &rest[i + 1..]));
            }
            ')' | ']' if !quoted => depth -= 1,
            ';' if !quoted && depth == 0 => {
                args.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    None
}

/// `subject()OP value` → (operator, value).
fn compare(s: &str, subject: &str) -> Option<(&'static str, String)> {
    let rest = s.strip_prefix(subject)?.strip_prefix("()")?.trim_start();
    OPS.iter()
        .find_map(|(name, sym)| rest.strip_prefix(sym).map(|v| (*name, v.trim().to_owned())))
}

/// Reads kind, operator and values from a `table:condition`.
pub(crate) fn parse_condition(cond: &str, v: &mut ContentValidation) -> bool {
    let c = cond.trim();
    let c = c
        .strip_prefix("of:")
        .or_else(|| c.strip_prefix("oooc:"))
        .or_else(|| c.strip_prefix("ooo:"))
        .unwrap_or(c)
        .trim();
    if let Some((args, _)) = call(c, "cell-content-is-in-list") {
        v.kind = "list".into();
        if args.iter().all(|a| a.starts_with('"')) {
            v.list_items = args
                .iter()
                .map(|a| {
                    let inner = a.strip_prefix('"').unwrap_or(a);
                    let inner = inner.strip_suffix('"').unwrap_or(inner);
                    inner.replace("\"\"", "\"")
                })
                .collect();
        } else {
            v.formula1 = Some(args.join(";"));
        }
        return true;
    }
    if let Some((args, _)) = call(c, "is-true-formula") {
        v.kind = "custom".into();
        v.formula1 = Some(args.join(";"));
        return true;
    }
    let mut rest = c;
    let mut subject = "cell-content";
    let kind = [
        ("cell-content-is-whole-number()", "whole"),
        ("cell-content-is-decimal-number()", "decimal"),
        ("cell-content-is-date()", "date"),
        ("cell-content-is-time()", "time"),
    ]
    .iter()
    .find_map(|(p, k)| {
        rest.strip_prefix(p).map(|r| {
            rest = r.trim_start().strip_prefix("and").unwrap_or(r).trim_start();
            *k
        })
    });
    v.kind = match kind {
        Some(k) => k.to_owned(),
        None if rest.starts_with("cell-content-text-length") => {
            subject = "cell-content-text-length";
            "textLength".to_owned()
        }
        None => return false,
    };
    for (name, op) in [
        ("-is-between", "between"),
        ("-is-not-between", "notBetween"),
    ] {
        if let Some((args, _)) = call(rest, &format!("{subject}{name}")) {
            v.operator = op.into();
            v.formula1 = args.first().cloned();
            v.formula2 = args.get(1).cloned();
            return true;
        }
    }
    if let Some((op, val)) = compare(rest, subject) {
        v.operator = op.into();
        v.formula1 = Some(val);
        return true;
    }
    false
}

fn write_message(out: &mut String, el: &str, m: &ValidationMessage, error: bool) {
    out.push_str(&format!(
        r#"<table:{el} table:title="{}" table:display="{}""#,
        escape(&m.title),
        m.display
    ));
    if error {
        let kind = match m.kind.as_str() {
            "warning" | "information" => m.kind.as_str(),
            _ => "stop",
        };
        out.push_str(&format!(r#" table:message-type="{kind}""#));
    }
    out.push('>');
    if !m.text.is_empty() {
        for line in m.text.split('\n') {
            out.push_str("<text:p>");
            write_text(out, line);
            out.push_str("</text:p>");
        }
    }
    out.push_str(&format!("</table:{el}>"));
}

/// §9.4.4 `table:content-validations`.
pub(crate) fn write_validations(out: &mut String, rules: &[ContentValidation]) {
    if rules.is_empty() {
        return;
    }
    out.push_str("<table:content-validations>");
    for v in rules {
        out.push_str(&format!(
            r#"<table:content-validation table:name="{}""#,
            escape(&v.name)
        ));
        if let Some(c) = condition(v) {
            out.push_str(&format!(r#" table:condition="{}""#, escape(&c)));
        }
        if let Some(b) = &v.base {
            out.push_str(&format!(r#" table:base-cell-address="{}""#, escape(b)));
        }
        out.push_str(&format!(
            r#" table:allow-empty-cell="{}" table:display-list="{}">"#,
            v.allow_empty,
            if v.show_list { "unsorted" } else { "none" }
        ));
        if let Some(h) = &v.help {
            write_message(out, "help-message", h, false);
        }
        if let Some(e) = &v.error {
            write_message(out, "error-message", e, true);
        }
        out.push_str("</table:content-validation>");
    }
    out.push_str("</table:content-validations>");
}

fn read_message(e: &Element) -> ValidationMessage {
    ValidationMessage {
        title: e.attr(TABLE, "title").unwrap_or_default().to_owned(),
        text: paragraphs_text(e),
        display: e.attr(TABLE, "display") != Some("false"),
        kind: e.attr(TABLE, "message-type").unwrap_or("stop").to_owned(),
    }
}

/// The rules of `office:spreadsheet`'s `table:content-validations`.
pub(crate) fn read_validations(ss: &Element) -> Vec<ContentValidation> {
    let mut out = Vec::new();
    for list in ss.children_named(TABLE, "content-validations") {
        for e in list.children_named(TABLE, "content-validation") {
            let Some(name) = e.attr(TABLE, "name") else {
                continue;
            };
            let mut v = ContentValidation {
                name: name.to_owned(),
                kind: "any".into(),
                operator: "between".into(),
                allow_empty: e.attr(TABLE, "allow-empty-cell") != Some("false"),
                show_list: e.attr(TABLE, "display-list") != Some("none"),
                base: e.attr(TABLE, "base-cell-address").map(str::to_owned),
                help: e.child(TABLE, "help-message").map(read_message),
                error: e.child(TABLE, "error-message").map(read_message),
                ..ContentValidation::default()
            };
            if let Some(c) = e.attr(TABLE, "condition") {
                if !parse_condition(c, &mut v) {
                    v.kind = "any".into();
                }
            }
            if out.len() < 10_000 {
                out.push(v);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(v: &ContentValidation) -> ContentValidation {
        let mut back = ContentValidation {
            operator: "between".into(),
            ..ContentValidation::default()
        };
        assert!(parse_condition(&condition(v).unwrap(), &mut back), "{v:?}");
        back
    }

    #[test]
    fn conditions_round_trip() {
        let rule = |kind: &str, op: &str, f1: &str, f2: Option<&str>| ContentValidation {
            kind: kind.into(),
            operator: op.into(),
            formula1: Some(f1.into()),
            formula2: f2.map(str::to_owned),
            ..ContentValidation::default()
        };
        for v in [
            rule("whole", "between", "1", Some("10")),
            rule("decimal", "greaterThanOrEqual", "0.5", None),
            rule(
                "date",
                "notBetween",
                "DATE(2026;1;1)",
                Some("DATE(2026;12;31)"),
            ),
            rule("time", "lessThan", "0.5", None),
            rule("textLength", "lessThanOrEqual", "20", None),
            rule("whole", "notEqual", "[.$B$1]", None),
            rule("custom", "between", "ISNUMBER([.A1])", None),
            rule("list", "between", "[$'Danh mục'.$A$1:.$A$5]", None),
        ] {
            let back = round(&v);
            assert_eq!(
                (&back.kind, &back.formula1, &back.formula2),
                (&v.kind, &v.formula1, &v.formula2),
                "{v:?}"
            );
            if !matches!(v.kind.as_str(), "custom" | "list") {
                assert_eq!(back.operator, v.operator);
            }
        }
        let list = ContentValidation {
            kind: "list".into(),
            list_items: vec!["Hà Nội".into(), "a;b".into(), "say \"hi\"".into()],
            ..ContentValidation::default()
        };
        assert_eq!(round(&list).list_items, list.list_items);
    }
}
