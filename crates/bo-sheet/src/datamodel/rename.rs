//! Renaming a sheet table keeps everything of the data model that names it: the table list,
//! relationships, home tables, expressions, and the fields of pivot tables over the model.

use super::expr::parse_spanned;
use super::DataModel;
use bo_model::sheet::Workbook;

/// The spelling of table `name` in an expression.
fn spelled(name: &str) -> String {
    let plain = name
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
    if plain {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// `src` with table `old` called `new`; an expression that does not parse stays as it is.
fn rename_in(src: &str, old: &str, new: &str) -> String {
    let Ok((expr, spans)) = parse_spanned(src) else {
        return src.to_owned();
    };
    let chars: Vec<char> = src.chars().collect();
    let text = |(a, b): (usize, usize)| chars.get(a..b).map(|c| c.iter().collect::<String>());
    let old = old.to_lowercase();
    let is_table = |s: &str| {
        let s = s.trim();
        let s = match s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
            Some(q) => q.replace("''", "'"),
            None => s.to_owned(),
        };
        s.to_lowercase() == old
    };
    if !expr.tables().iter().any(|t| t.to_lowercase() == old)
        && !expr.columns().iter().any(|(t, _)| t.to_lowercase() == old)
    {
        return src.to_owned();
    }
    // A call's name is never a table: its span has arguments or parentheses after it.
    let mut hits: Vec<(usize, usize)> = spans
        .iter()
        .filter(|s| s.args.is_empty() && !matches!(chars.get(s.name.1), Some('(')))
        .map(|s| s.name)
        .filter(|r| text(*r).is_some_and(|x| is_table(&x)))
        .collect();
    hits.sort_unstable();
    hits.dedup();
    let mut out = String::with_capacity(src.len());
    let mut from = 0;
    for (a, b) in hits {
        out.extend(chars.get(from..a).into_iter().flatten());
        out.push_str(&spelled(new));
        from = b;
    }
    out.extend(chars.get(from..).into_iter().flatten());
    out
}

/// Follow the new name `new` of sheet table `old`. Returns whether the model names it.
pub fn rename_table(wb: &mut Workbook, old: &str, new: &str) -> bool {
    let mut dm = DataModel::read(wb);
    if dm.table(old).is_none() {
        return false;
    }
    let low = old.to_lowercase();
    let own = |s: &mut String| {
        if s.to_lowercase() == low {
            new.clone_into(s);
        }
    };
    for t in &mut dm.tables {
        own(&mut t.name);
    }
    for r in &mut dm.relationships {
        own(&mut r.from_table);
        own(&mut r.to_table);
    }
    for c in &mut dm.columns {
        own(&mut c.table);
        c.expression = rename_in(&c.expression, old, new);
    }
    for m in &mut dm.measures {
        own(&mut m.table);
        m.expression = rename_in(&m.expression, old, new);
    }
    for cache in wb
        .pivot_caches
        .iter_mut()
        .filter(|c| dm.pivots.contains(&c.cache_id))
    {
        for f in &mut cache.fields {
            if let Some((t, rest)) = f.name.split_once('[') {
                if t.to_lowercase() == low {
                    f.name = format!("{new}[{rest}");
                }
            }
            if let Some(formula) = &mut f.formula {
                *formula = rename_in(formula, old, new);
            }
        }
    }
    dm.write(wb);
    true
}

#[cfg(test)]
mod tests {
    use super::rename_in;

    #[test]
    fn expressions_follow_the_table() {
        for (src, want) in [
            ("SUM(Sales[Qty])", "SUM(Orders[Qty])"),
            (
                "= SUMX(sales, 'Sales'[Qty] * 2)",
                "= SUMX(Orders, Orders[Qty] * 2)",
            ),
            (
                "COUNTROWS(FILTER(Sales, Sales[N] = \"Sales\"))",
                "COUNTROWS(FILTER(Orders, Orders[N] = \"Sales\"))",
            ),
            // Another table, a measure and text of the same spelling.
            (
                "SUM(Sales2[Qty]) + [Sales] & \"Sales[Qty]\"",
                "SUM(Sales2[Qty]) + [Sales] & \"Sales[Qty]\"",
            ),
            ("SUM(Sales[", "SUM(Sales["),
        ] {
            assert_eq!(rename_in(src, "Sales", "Orders"), want, "{src}");
        }
        assert_eq!(
            rename_in("COUNTROWS(Sales)", "Sales", "Đơn.hàng"),
            "COUNTROWS(Đơn.hàng)"
        );
    }
}
