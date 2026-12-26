//! Formulas stored with the text, date and content rules of conditional formatting
//! (ECMA-376 Part 1, §18.3.1.43 `formula`): a reader that does not know the rule type
//! evaluates these instead.

use bo_model::sheet::CfRule;

/// Kinds of text rules: `(type §18.18.12, operator §18.18.15)`.
const TEXT: [(&str, &str); 4] = [
    ("containsText", "containsText"),
    ("notContainsText", "notContains"),
    ("beginsWith", "beginsWith"),
    ("endsWith", "endsWith"),
];
/// Rules on what a cell holds.
const CONTENT: [&str; 4] = [
    "containsBlanks",
    "notContainsBlanks",
    "containsErrors",
    "notContainsErrors",
];

/// `"text"` literal for formulas.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Makes `rule` a text rule of `kind` on `text`; `false` for an unknown kind.
pub(crate) fn text_rule(rule: &mut CfRule, kind: &str, text: &str, cell: &str) -> bool {
    let Some((kind, operator)) = TEXT.into_iter().find(|(k, _)| *k == kind) else {
        return false;
    };
    let t = quoted(text);
    rule.kind = kind.into();
    rule.operator = Some(operator.into());
    rule.text = Some(text.to_owned());
    rule.formulas = vec![match kind {
        "notContainsText" => format!("ISERROR(SEARCH({t},{cell}))"),
        "beginsWith" => format!("LEFT({cell},LEN({t}))={t}"),
        "endsWith" => format!("RIGHT({cell},LEN({t}))={t}"),
        _ => format!("NOT(ISERROR(SEARCH({t},{cell})))"),
    }];
    true
}

/// Whether `kind` is a text rule.
pub(crate) fn is_text(kind: &str) -> bool {
    TEXT.iter().any(|(k, _)| *k == kind)
}

/// Makes `rule` one on blank cells or errors; `false` for an unknown kind.
pub(crate) fn content_rule(rule: &mut CfRule, kind: &str, cell: &str) -> bool {
    let formula = match kind {
        "containsBlanks" => format!("LEN(TRIM({cell}))=0"),
        "notContainsBlanks" => format!("LEN(TRIM({cell}))>0"),
        "containsErrors" => format!("ISERROR({cell})"),
        "notContainsErrors" => format!("NOT(ISERROR({cell}))"),
        _ => return false,
    };
    rule.kind = kind.into();
    rule.formulas = vec![formula];
    true
}

/// Whether `kind` is a rule on blank cells or errors.
pub(crate) fn is_content(kind: &str) -> bool {
    CONTENT.contains(&kind)
}

/// Condition of a date rule (§18.18.82 `ST_TimePeriod`) on `cell`; `None` for an unknown
/// period. Weeks begin on Sunday.
pub(crate) fn period(name: &str, c: &str) -> Option<String> {
    let day = format!("FLOOR({c},1)");
    let month = |by: i32| {
        let m = if by == 0 {
            "TODAY()".to_owned()
        } else {
            format!("EDATE(TODAY(),{by})")
        };
        format!("AND(MONTH({c})=MONTH({m}),YEAR({c})=YEAR({m}))")
    };
    // Days since the first day of this week.
    let week = |from: i32| {
        let since = format!("{day}-TODAY()+WEEKDAY(TODAY())-1");
        format!("AND({since}>={from},{since}<={})", from + 6)
    };
    Some(match name {
        "today" => format!("{day}=TODAY()"),
        "yesterday" => format!("{day}=TODAY()-1"),
        "tomorrow" => format!("{day}=TODAY()+1"),
        "last7Days" => format!("AND(TODAY()-{day}<=6,{day}<=TODAY())"),
        "lastWeek" => week(-7),
        "thisWeek" => week(0),
        "nextWeek" => week(7),
        "lastMonth" => month(-1),
        "thisMonth" => month(0),
        "nextMonth" => month(1),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::cf::{add_rule, evaluate, CfRuleSpec, CfStyle};
    use crate::cf_manage::spec_of;
    use bo_model::sheet::{Cell, CellRange, CellValue, Workbook};

    fn style() -> CfStyle {
        CfStyle {
            fill: Some("FF0000".into()),
            ..CfStyle::default()
        }
    }

    /// Rows of A1:A6 a rule formats; the rule reads back as it was given.
    fn hits(values: &[CellValue], spec: &CfRuleSpec) -> Vec<u32> {
        let mut wb = Workbook::new();
        for (i, v) in values.iter().enumerate() {
            wb.sheets[0].set_cell(i as u32, 0, Cell::new(v.clone()));
        }
        assert!(add_rule(
            &mut wb,
            0,
            CellRange::parse("A1:A6").unwrap(),
            spec
        ));
        assert_eq!(
            spec_of(&wb, &wb.sheets[0].conditional_formats[0].rules[0]).as_ref(),
            Some(spec)
        );
        let m = evaluate(&wb, 0, 0..6, 0..1, Some(46_379.0));
        (0..6).filter(|r| m.contains_key(&(*r, 0))).collect()
    }

    #[test]
    fn text_and_content_rules() {
        let v: Vec<CellValue> = ["Hà Nội", "nội thành", "Huế"]
            .iter()
            .map(|t| CellValue::Text((*t).into()))
            .collect();
        let text = |kind: &str| CfRuleSpec::ContainsText {
            text: "nội".into(),
            kind: kind.into(),
            style: style(),
        };
        assert_eq!(hits(&v, &text("containsText")), [0, 1]);
        assert_eq!(hits(&v, &text("beginsWith")), [1]);
        assert_eq!(hits(&v, &text("endsWith")), [0]);
        assert!(hits(&v, &text("notContainsText")).starts_with(&[2]));
        let content = |kind: &str| CfRuleSpec::Content {
            content: kind.into(),
            style: style(),
        };
        assert_eq!(hits(&v, &content("containsBlanks")), [3, 4, 5]);
        assert_eq!(hits(&v, &content("notContainsBlanks")), [0, 1, 2]);
    }

    #[test]
    fn averages_and_unique_values() {
        let v: Vec<CellValue> = [1.0, 2.0, 2.0, 7.0].map(CellValue::Number).to_vec();
        let average = |below, equal, std_dev| CfRuleSpec::AboveAverage {
            below,
            equal,
            std_dev,
            style: style(),
        };
        // The mean is 3, the deviation of the four numbers about 2.35.
        assert_eq!(hits(&v, &average(false, false, 0)), [3]);
        assert_eq!(hits(&v, &average(true, false, 0)), [0, 1, 2]);
        assert_eq!(hits(&v, &average(false, false, 1)), [3]);
        let same = |unique| CfRuleSpec::DuplicateValues {
            unique,
            style: style(),
        };
        assert_eq!(hits(&v, &same(false)), [1, 2]);
        assert_eq!(hits(&v, &same(true)), [0, 3]);
    }

    #[test]
    fn dates_of_a_period() {
        // Wednesday 23 December 2026.
        let today = 46_379.0;
        let v: Vec<CellValue> = [-7.0, -1.0, 0.25, 1.0, 7.0, 40.0]
            .map(|d| CellValue::Number(today + d))
            .to_vec();
        let p = |period: &str| CfRuleSpec::TimePeriod {
            period: period.into(),
            style: style(),
        };
        assert_eq!(hits(&v, &p("yesterday")), [1]);
        assert_eq!(hits(&v, &p("today")), [2]);
        assert_eq!(hits(&v, &p("tomorrow")), [3]);
        assert_eq!(hits(&v, &p("last7Days")), [1, 2]);
        assert_eq!(hits(&v, &p("lastWeek")), [0]);
        assert_eq!(hits(&v, &p("thisWeek")), [1, 2, 3]);
        assert_eq!(hits(&v, &p("nextWeek")), [4]);
        assert_eq!(hits(&v, &p("thisMonth")), [0, 1, 2, 3, 4]);
        assert_eq!(hits(&v, &p("lastMonth")), [0_u32; 0]);
        assert_eq!(hits(&v, &p("nextMonth")), [0_u32; 0]);
    }
}
