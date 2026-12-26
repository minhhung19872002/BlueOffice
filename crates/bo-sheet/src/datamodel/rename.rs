//! Renaming a sheet table or one of its columns keeps everything of the data model that names
//! it: the table list, relationships, home tables, expressions, and the fields of pivot tables
//! over the model.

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

/// The table a name of an expression is written for, without its quotes.
fn unquoted(s: &str) -> String {
    let s = s.trim();
    match s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        Some(q) => q.replace("''", "'"),
        None => s.to_owned(),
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
    let is_table = |s: &str| unquoted(s).to_lowercase() == old;
    if !expr.tables().iter().any(|t| t.to_lowercase() == old)
        && !expr.columns().iter().any(|(t, _)| t.to_lowercase() == old)
    {
        return src.to_owned();
    }
    // A call's name is never a table: its span has arguments or parentheses after it.
    let hits: Vec<(usize, usize)> = spans
        .iter()
        .filter(|s| s.args.is_empty() && !matches!(chars.get(s.name.1), Some('(')))
        .map(|s| s.name)
        .filter(|r| text(*r).is_some_and(|x| is_table(&x)))
        .collect();
    replaced(&chars, hits, &spelled(new))
}

/// `chars` with `text` in place of the character ranges `hits`.
fn replaced(chars: &[char], mut hits: Vec<(usize, usize)>, text: &str) -> String {
    hits.sort_unstable();
    hits.dedup();
    let mut out = String::with_capacity(chars.len());
    let mut from = 0;
    for (a, b) in hits {
        out.extend(chars.get(from..a).into_iter().flatten());
        out.push_str(text);
        from = b;
    }
    out.extend(chars.get(from..).into_iter().flatten());
    out
}

/// `src` with column `old` of `table` called `new`. `home`: the table whose rows a calculated
/// column is evaluated for. `[old]` alone is the column where the rows are those of the table
/// (`bare`: no measure has that name, which would come first).
fn rename_column_in(
    src: &str,
    table: &str,
    old: &str,
    new: &str,
    home: Option<&str>,
    bare: bool,
) -> String {
    let Ok((_, spans)) = parse_spanned(src) else {
        return src.to_owned();
    };
    let chars: Vec<char> = src.chars().collect();
    let text = |(a, b): (usize, usize)| {
        chars
            .get(a..b)
            .map(|c| c.iter().collect::<String>())
            .unwrap_or_default()
    };
    let (table, old) = (table.to_lowercase(), old.to_lowercase());
    let is_table = |s: &str| unquoted(s).to_lowercase() == table;
    let is_column = |r: (usize, usize)| {
        let t = text(r);
        (t.trim().strip_prefix('[').and_then(|x| x.strip_suffix(']')))
            .is_some_and(|c| c.trim().replace("]]", "]").to_lowercase() == old)
    };
    let within = |r: (usize, usize), of: (usize, usize)| of.0 <= r.0 && r.1 <= of.1;
    // The table whose rows the innermost iterator around `at` goes through.
    let rows_of = |at: (usize, usize)| -> Option<String> {
        let call = spans
            .iter()
            .filter(|s| {
                let f = text(s.name).to_uppercase();
                matches!(f.as_str(), "SUMX" | "AVERAGEX" | "MINX" | "MAXX" | "FILTER")
                    && s.args.get(1).is_some_and(|a| within(at, *a))
            })
            .max_by_key(|s| s.all.0);
        match call {
            Some(c) => spans
                .iter()
                .filter(|s| s.args.is_empty() && within(s.name, c.args[0]))
                .map(|s| text(s.name))
                .find(|n| !n.starts_with('[')),
            None => home.map(str::to_owned),
        }
    };
    let hits = spans
        .iter()
        .filter_map(|s| {
            if s.column.1 > s.column.0 {
                return (is_table(&text(s.name)) && is_column(s.column)).then_some(s.column);
            }
            (bare && is_column(s.name) && rows_of(s.name).is_some_and(|t| is_table(&t)))
                .then_some(s.name)
        })
        .collect();
    replaced(&chars, hits, &format!("[{}]", new.replace(']', "]]")))
}

/// Follow the new name `new` of column `old` of sheet table `table`. Returns whether the
/// model has the table.
pub fn rename_column(wb: &mut Workbook, table: &str, old: &str, new: &str) -> bool {
    let mut dm = DataModel::read(wb);
    if dm.table(table).is_none() {
        return false;
    }
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let own = |t: &str, c: &mut String| {
        if same(t, table) && same(c, old) {
            new.clone_into(c);
        }
    };
    for r in &mut dm.relationships {
        own(&r.from_table, &mut r.from_column);
        own(&r.to_table, &mut r.to_column);
    }
    let bare = dm.measure(old).is_none();
    for c in &mut dm.columns {
        c.expression = rename_column_in(&c.expression, table, old, new, Some(&c.table), bare);
    }
    for m in &mut dm.measures {
        m.expression = rename_column_in(&m.expression, table, old, new, None, bare);
    }
    for cache in wb
        .pivot_caches
        .iter_mut()
        .filter(|c| dm.pivots.contains(&c.cache_id))
    {
        for f in &mut cache.fields {
            if let Some((t, c)) = f.name.split_once('[') {
                let c = c.strip_suffix(']').unwrap_or(c);
                if same(t, table) && same(c, old) && !f.derived {
                    f.name = format!("{t}[{new}]");
                }
            }
            if let Some(formula) = &mut f.formula {
                *formula = rename_column_in(formula, table, old, new, None, bare);
            }
        }
    }
    dm.write(wb);
    true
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
    use super::{rename_column_in, rename_in};

    #[test]
    fn expressions_follow_the_column() {
        let measure = |s| rename_column_in(s, "Sales", "Qty", "Số [1]", None, true);
        for (src, want) in [
            ("SUM(Sales[Qty])", "SUM(Sales[Số [1]]])"),
            ("SUM('sales'[qty])+[Qty]", "SUM('sales'[Số [1]]])+[Qty]"),
            ("SUM(Other[Qty])", "SUM(Other[Qty])"),
            (
                "SUMX(FILTER(Sales, [Qty]>1), [Qty]*Sales[Price]) & \"[Qty]\"",
                "SUMX(FILTER(Sales, [Số [1]]]>1), [Số [1]]]*Sales[Price]) & \"[Qty]\"",
            ),
            ("SUMX(Other, [Qty])", "SUMX(Other, [Qty])"),
        ] {
            assert_eq!(measure(src), want, "{src}");
        }
        let column = |s, home, bare| rename_column_in(s, "Sales", "Qty", "N", Some(home), bare);
        assert_eq!(column("[Qty]*2", "Sales", true), "[N]*2");
        assert_eq!(column("[Qty]*2", "Other", true), "[Qty]*2");
        // A measure of that name comes first.
        assert_eq!(column("[Qty]*2", "Sales", false), "[Qty]*2");
    }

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
