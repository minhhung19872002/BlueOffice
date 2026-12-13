//! Cell range address lists: ODF 1.3 Part 3, §18.3.6 `cellRangeAddressList`
//! (`'Sheet'.A1:'Sheet'.C5 'Sheet'.$1:'Sheet'.$2`) ↔ the A1 lists of defined names
//! (ECMA-376 Part 1, §18.2.5: `'Sheet'!$A$1:$C$5,'Sheet'!$1:$2`).

/// Splits at `sep` outside single-quoted sheet names.
fn split_outside_quotes(s: &str, sep: impl Fn(char) -> bool) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (i, c) in s.char_indices() {
        if c == '\'' {
            quoted = !quoted;
        } else if !quoted && sep(c) {
            out.push(&s[start..i]);
            start = i + c.len_utf8();
        }
    }
    out.push(&s[start..]);
    out.into_iter().filter(|p| !p.trim().is_empty()).collect()
}

/// A quoted ODF sheet name.
fn quote(sheet: &str) -> String {
    format!("'{}'", sheet.replace('\'', "''"))
}

/// The sheet name of `'It''s'` or `Sheet1`.
fn unquote(s: &str) -> String {
    let s = s.trim();
    match s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        Some(inner) => inner.replace("''", "'"),
        None => s.to_owned(),
    }
}

/// Position of the last `sep` outside quotes.
fn last_outside_quotes(s: &str, sep: char) -> Option<usize> {
    let mut quoted = false;
    let mut found = None;
    for (i, c) in s.char_indices() {
        if c == '\'' {
            quoted = !quoted;
        } else if !quoted && c == sep {
            found = Some(i);
        }
    }
    found
}

/// A1 list (`'Sheet'!$A$1:$C$5,Sheet!$1:$2`) → ODF address list; references without a
/// sheet use `default_sheet`. Parts that are not plain references are dropped.
pub fn a1_to_odf_ranges(a1: &str, default_sheet: &str) -> String {
    let mut out = Vec::new();
    for part in split_outside_quotes(a1.trim().trim_start_matches('='), |c| c == ',') {
        let part = part.trim();
        let (sheet, refs) = match last_outside_quotes(part, '!') {
            Some(i) => (unquote(&part[..i]), &part[i + 1..]),
            None => (default_sheet.to_owned(), part),
        };
        let ok =
            |r: &str| !r.is_empty() && r.chars().all(|c| c == '$' || c.is_ascii_alphanumeric());
        let q = quote(&sheet);
        match refs.split_once(':') {
            Some((a, b)) if ok(a) && ok(b) => {
                out.push(format!(
                    "{q}.{}:{q}.{}",
                    a.to_ascii_uppercase(),
                    b.to_ascii_uppercase()
                ));
            }
            None if ok(refs) => out.push(format!("{q}.{}", refs.to_ascii_uppercase())),
            _ => {}
        }
    }
    out.join(" ")
}

/// One ODF cell address → (sheet, reference).
fn odf_address(s: &str) -> Option<(Option<String>, String)> {
    let s = s.trim();
    let i = last_outside_quotes(s, '.')?;
    let sheet = s[..i].trim_start_matches('$');
    let r = &s[i + 1..];
    if r.is_empty() || !r.chars().all(|c| c == '$' || c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(((!sheet.is_empty()).then(|| unquote(sheet)), r.to_owned()))
}

/// ODF address list → (sheet, A1 range without the sheet) per range; `None` sheet = the
/// table that holds the attribute.
pub fn odf_ranges(list: &str) -> Vec<(Option<String>, String)> {
    let mut out = Vec::new();
    for item in split_outside_quotes(list, char::is_whitespace) {
        let parts = split_outside_quotes(item, |c| c == ':');
        let Some((sheet, a)) = parts.first().and_then(|p| odf_address(p)) else {
            continue;
        };
        match parts.get(1).and_then(|p| odf_address(p)) {
            Some((_, b)) => out.push((sheet, format!("{a}:{b}"))),
            None if parts.len() == 1 => out.push((sheet, a)),
            None => {}
        }
        if out.len() >= 10_000 {
            break;
        }
    }
    out
}

/// ODF address list → A1 list with every range on its sheet (`default_sheet` when the address
/// has none).
pub fn odf_to_a1_ranges(list: &str, default_sheet: &str) -> String {
    odf_ranges(list)
        .into_iter()
        .map(|(sheet, r)| {
            let s = sheet.as_deref().unwrap_or(default_sheet);
            format!("'{}'!{r}", s.replace('\'', "''"))
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_round_trip() {
        let odf = a1_to_odf_ranges("'Sổ 2'!$A:$A,'Sổ 2'!$1:$1", "x");
        assert_eq!(odf, "'Sổ 2'.$A:'Sổ 2'.$A 'Sổ 2'.$1:'Sổ 2'.$1");
        assert_eq!(odf_to_a1_ranges(&odf, "x"), "'Sổ 2'!$A:$A,'Sổ 2'!$1:$1");
        let odf = a1_to_odf_ranges("'It''s.v2'!$a$1:$C$5,B2", "Main");
        assert_eq!(odf, "'It''s.v2'.$A$1:'It''s.v2'.$C$5 'Main'.B2");
        assert_eq!(
            odf_to_a1_ranges(&odf, "x"),
            "'It''s.v2'!$A$1:$C$5,'Main'!B2"
        );
        assert_eq!(odf_to_a1_ranges(".A1:.B2 $S.C3", "T"), "'T'!A1:B2,'S'!C3");
        assert_eq!(a1_to_odf_ranges("#REF!", "x"), "");
        assert_eq!(odf_to_a1_ranges("garbage", "x"), "");
    }
}
