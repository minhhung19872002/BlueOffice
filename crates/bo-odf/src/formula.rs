//! Formula text between A1 (SpreadsheetML, ECMA-376 Part 1, §18.17) and
//! OpenFormula (ODF 1.3 Part 4, §5), the attribute value carrying the `of:` namespace prefix
//! (Part 3, §19.643 `table:formula`):
//!
//! * references are written in brackets (`[.A1]`, `[.A1:.B2]`, `[.A:.C]`, `[Sheet2.A1]`,
//!   `['My sheet'.A1]`, §5.8), those of other workbooks (`[1]Sheet!A1`) with a source
//!   (`['1'#Sheet.A1]`);
//! * function parameters are separated by `;` (§5.6), the columns and rows of an inline array
//!   by `;` and `|` (§5.13), references joined to one by `~` and intersected by `!` (§5.5);
//! * a name of one sheet is `'Sheet'.Name` (§5.11);
//! * functions the specification does not define carry the prefix of their definer (§5.7,
//!   `COM.MICROSOFT.XLOOKUP`), where files of the other kind say `_xlfn.`
//!   ([MS-XLSX] §2.2.2).

/// Future functions ([MS-XLSX] §2.2.2, stored as `_xlfn.NAME`) that OpenFormula defines under
/// the same name.
const SHARED: &str = "ACOT ACOTH ARABIC BASE BITAND BITLSHIFT BITOR BITRSHIFT BITXOR COMBINA COT \
COTH CSC CSCH DAYS DECIMAL GAMMA GAUSS IFNA IMCOSH IMCOT IMCSC IMCSCH IMSEC IMSECH IMSINH IMTAN \
ISFORMULA ISOWEEKNUM MUNIT NUMBERVALUE PDURATION PERMUTATIONA PHI RRI SEC SECH SHEET SHEETS \
UNICHAR UNICODE XOR";

/// Functions that have another name in OpenFormula (Part 4, §6.18.11 `LEGACY.CHIDIST` …): the
/// name without its prefix, the OpenFormula name.
const RENAMED: [(&str, &str); 11] = [
    ("CHIDIST", "LEGACY.CHIDIST"),
    ("CHIINV", "LEGACY.CHIINV"),
    ("CHITEST", "LEGACY.CHITEST"),
    ("FDIST", "LEGACY.FDIST"),
    ("FINV", "LEGACY.FINV"),
    ("NORMSDIST", "LEGACY.NORMSDIST"),
    ("NORMSINV", "LEGACY.NORMSINV"),
    ("TDIST", "LEGACY.TDIST"),
    ("_xlfn.SKEW.P", "SKEWP"),
    ("_xlfn.FORMULATEXT", "FORMULA"),
    ("_xlfn.BINOM.DIST.RANGE", "B"),
];

/// Functions of ECMA-376 Part 1, §18.17.7 (no storage prefix) that OpenFormula does not define.
const UNDEFINED: &str = "BAHTTEXT CUBEKPIMEMBER CUBEMEMBER CUBEMEMBERPROPERTY CUBERANKEDMEMBER \
CUBESET CUBESETCOUNT CUBEVALUE DBCS PHONETIC RTD USDOLLAR";

/// §5.7: the definer of functions that are not in the specification.
const DEFINER: &str = "COM.MICROSOFT.";

fn listed(list: &str, name: &str) -> bool {
    list.split_whitespace().any(|n| n == name)
}

/// `id` without `prefix`, whatever its case.
fn without<'a>(id: &'a str, prefix: &str) -> Option<&'a str> {
    let head = id.get(..prefix.len())?;
    (head.eq_ignore_ascii_case(prefix) && id.len() > prefix.len()).then(|| &id[prefix.len()..])
}

/// A function name of a SpreadsheetML formula → OpenFormula.
fn function_to(name: &str) -> String {
    let upper = name.to_uppercase();
    if let Some((_, to)) = RENAMED
        .iter()
        .find(|(from, _)| from.to_uppercase() == upper)
    {
        return (*to).to_owned();
    }
    let future = without(name, "_xlfn._xlws.").or_else(|| without(name, "_xlfn."));
    match future {
        Some(f) if listed(SHARED, &f.to_uppercase()) => f.to_owned(),
        Some(f) => format!("{DEFINER}{f}"),
        None if listed(UNDEFINED, &upper) => format!("{DEFINER}{name}"),
        None => name.to_owned(),
    }
}

/// An OpenFormula function name → the name SpreadsheetML stores.
fn function_from(name: &str) -> String {
    let upper = name.to_uppercase();
    if let Some((from, _)) = RENAMED.iter().find(|(_, to)| *to == upper) {
        return (*from).to_owned();
    }
    if listed(SHARED, &upper) {
        return format!("_xlfn.{name}");
    }
    match without(name, DEFINER) {
        Some(f) => match f.to_uppercase().as_str() {
            u if listed(UNDEFINED, u) => f.to_owned(),
            "FILTER" | "SORT" => format!("_xlfn._xlws.{f}"),
            _ => format!("_xlfn.{f}"),
        },
        None => name.to_owned(),
    }
}

/// Whether `s` is a column (`B`, `$AB`), a row (`3`, `$3`) and both (`$B$7`).
fn cell_parts(s: &str) -> Option<(bool, bool)> {
    let t = s.strip_prefix('$').unwrap_or(s);
    let letters = t.chars().take_while(char::is_ascii_alphabetic).count();
    let rest = &t[letters..];
    if letters == 0 {
        let row = !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
        return (row && !rest.starts_with('0')).then_some((false, true));
    }
    if letters > 3 {
        return None;
    }
    if rest.is_empty() {
        return Some((true, false));
    }
    let row = rest.strip_prefix('$').unwrap_or(rest);
    let digits = !row.is_empty() && row.chars().all(|c| c.is_ascii_digit());
    (digits && !row.starts_with('0')).then_some((true, true))
}

/// Whether `s` is a cell reference such as `A1`, `$B$7`.
fn is_cell(s: &str) -> bool {
    cell_parts(s) == Some((true, true))
}

/// Characters of names, functions, numbers and cell addresses.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '\\' | '?')
}

/// The end of the text quoted by `q` that starts at `i`, quotes inside it doubled.
fn quoted_end(c: &[char], i: usize, q: char) -> usize {
    let mut j = i + 1;
    while j < c.len() {
        if c[j] == q {
            if c.get(j + 1) != Some(&q) {
                return j + 1;
            }
            j += 1;
        }
        j += 1;
    }
    c.len()
}

/// The end of the bracket group starting at `i`; inside a structured reference `'` escapes the
/// next character of a column name.
fn group_end(c: &[char], i: usize) -> usize {
    let mut depth = 0_usize;
    let mut j = i;
    while j < c.len() {
        match c[j] {
            '\'' => j += 1,
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return j + 1;
                }
            }
            _ => {}
        }
        j += 1;
    }
    c.len()
}

/// A structured reference (`Table[[#This Row],[Mã]]`) with the separators between its items
/// changed.
fn structured(c: &[char], from: char, to: char, out: &mut String) {
    // `T[a, b]` is one column, `T[[a],[b]]` has items.
    let items = c.get(1) == Some(&'[');
    let mut depth = 0_usize;
    let mut k = 0;
    while k < c.len() {
        match c[k] {
            '\'' => {
                out.push('\'');
                k += 1;
                if let Some(n) = c.get(k) {
                    out.push(*n);
                }
                k += 1;
                continue;
            }
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            // Between the items; a column's own name is one level deeper.
            ch if ch == from && depth == 1 && items => {
                out.push(to);
                k += 1;
                continue;
            }
            _ => {}
        }
        out.push(c[k]);
        k += 1;
    }
}

/// The end of an error value (`#REF!`, `#N/A`, §5.12) that starts at `i`.
fn error_end(c: &[char], i: usize) -> Option<usize> {
    let rest: String = c[i..].iter().take(14).collect();
    [
        "#NULL!",
        "#DIV/0!",
        "#VALUE!",
        "#REF!",
        "#NAME?",
        "#NUM!",
        "#N/A",
        "#SPILL!",
        "#CALC!",
        "#GETTING_DATA",
    ]
    .iter()
    .find(|e| rest.starts_with(**e))
    .map(|e| i + e.chars().count())
}

/// Whether a sheet name needs quotes in an A1 formula.
fn needs_quotes(name: &str) -> bool {
    !name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        || name.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        || is_cell(name)
}

/// A sheet name between quotes, or as it is.
fn unquote(s: &str) -> String {
    match s.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        Some(t) => t.replace("''", "'"),
        None => s.to_owned(),
    }
}

/// The sheet part of an A1 reference.
#[derive(Default)]
struct Sheets {
    /// Number of the other workbook (`[1]`).
    book: Option<String>,
    /// The first sheet, quoted as written, and the last one of a 3-D reference.
    first: String,
    last: Option<String>,
    /// Where the text after `!` starts.
    end: usize,
}

/// The sheet part (`Sheet2!`, `'My sheet'!`, `[1]Sheet!`, `'[1]My sheet'!`, `[1]!`,
/// `S1:S3!`) at `i`.
fn sheets(c: &[char], i: usize) -> Option<Sheets> {
    let book = |t: &mut String| {
        let end = t.strip_prefix('[')?.find(']')?;
        let n = t[1..=end].to_owned();
        if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        t.drain(..end + 2);
        Some(n)
    };
    let mut s = Sheets::default();
    let quoted = c.get(i) == Some(&'\'');
    let mut name: String;
    if quoted {
        let end = quoted_end(c, i, '\'');
        name = c[i + 1..end.max(i + 2) - 1].iter().collect();
        s.end = end;
    } else {
        let mut j = i;
        if c.get(j) == Some(&'[') {
            j += 1;
            while c.get(j).is_some_and(char::is_ascii_digit) {
                j += 1;
            }
            if c.get(j) != Some(&']') {
                return None;
            }
            j += 1;
        }
        // At most one colon: a chain of them is no sheet part, and looking to its end from each
        // of its words would take time by the square of its length.
        let mut colons = 0;
        while j < c.len() && (is_word(c[j]) || (c[j] == ':' && colons == 0)) {
            colons += usize::from(c[j] == ':');
            j += 1;
        }
        name = c[i..j].iter().collect();
        s.end = j;
    }
    if c.get(s.end) != Some(&'!') {
        return None;
    }
    s.end += 1;
    s.book = book(&mut name);
    if name.contains('[') || (name.is_empty() && s.book.is_none()) {
        return None;
    }
    // A sheet name has no colon: `S1:S3!A1` goes over the sheets from S1 to S3.
    let wrap = |n: &str| {
        if quoted || n.contains(['.', ' ', '#']) {
            format!("'{n}'")
        } else {
            n.to_owned()
        }
    };
    match name.split_once(':') {
        Some((a, b)) if !a.is_empty() && !b.is_empty() => {
            s.first = wrap(a);
            s.last = Some(wrap(b));
        }
        Some(_) => return None,
        None if name.is_empty() => {}
        None => s.first = wrap(&name),
    }
    Some(s)
}

/// The A1 address or range (`A1`, `$A$1:B2`, `A:C`, `1:3`) at `i`: its two ends and where it
/// stops.
fn area(c: &[char], i: usize) -> Option<(String, Option<String>, usize)> {
    let word = |i: usize| {
        let mut j = i;
        while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '$') {
            j += 1;
        }
        let ends = !c
            .get(j)
            .is_some_and(|n| is_word(*n) || matches!(n, '(' | '[' | '!'));
        (c[i..j].iter().collect::<String>(), j, ends)
    };
    let (a, j, ends) = word(i);
    let kind = cell_parts(&a)?;
    if !ends {
        return None;
    }
    if c.get(j) == Some(&':') {
        let (b, k, ends) = word(j + 1);
        if ends && cell_parts(&b) == Some(kind) {
            return Some((a, Some(b), k));
        }
    }
    // A column or a row alone is a name or a number.
    (kind == (true, true)).then_some((a, None, j))
}

/// The reference at `i` as OpenFormula writes it, and where it stops.
fn reference(c: &[char], i: usize) -> Option<(String, usize)> {
    let s = sheets(c, i);
    let start = s.as_ref().map_or(i, |s| s.end);
    let s = s.unwrap_or_default();
    let source = s.book.map(|b| format!("'{b}'#")).unwrap_or_default();
    if start > i {
        // §5.8 ReferenceError.
        if c[start..].starts_with(&['#', 'R', 'E', 'F', '!']) {
            return Some(("[#REF!]".to_owned(), start + 5));
        }
    }
    let Some((a, b, end)) = area(c, start) else {
        if start == i {
            return None;
        }
        // §5.11: a name of a sheet or of another workbook.
        let mut j = start;
        while j < c.len() && is_word(c[j]) {
            j += 1;
        }
        let name: String = c[start..j].iter().collect();
        if name.is_empty() || c.get(j) == Some(&'(') {
            return None;
        }
        let sheet = match s.first.as_str() {
            "" => String::new(),
            q if q.starts_with('\'') => format!("{q}."),
            n => format!("'{n}'."),
        };
        return Some((format!("{source}{sheet}{name}"), j));
    };
    let mut out = format!("[{source}{}.{a}", s.first);
    if b.is_some() || s.last.is_some() {
        let last = s.last.unwrap_or_default();
        out.push_str(&format!(":{last}.{}", b.unwrap_or(a)));
    }
    out.push(']');
    Some((out, end))
}

/// What a bracket pair encloses.
#[derive(Clone, Copy, PartialEq)]
enum Nest {
    Call,
    Group,
    Array,
}

/// A1 formula text (without `=`) → `of:=…`.
pub fn to_openformula(a1: &str) -> String {
    let c: Vec<char> = a1.chars().collect();
    let mut out = String::from("of:=");
    let mut nest: Vec<Nest> = Vec::new();
    // Whether what was written last is a reference, for the intersection operator.
    let mut after_reference = false;
    let mut i = 0;
    while i < c.len() {
        let was_reference = std::mem::take(&mut after_reference);
        let ch = c[i];
        if ch == '"' {
            let end = quoted_end(&c, i, '"');
            out.extend(&c[i..end]);
            i = end;
            continue;
        }
        if let Some(end) = (ch == '#').then(|| error_end(&c, i)).flatten() {
            out.extend(&c[i..end]);
            i = end;
            continue;
        }
        if ch.is_whitespace() {
            let mut j = i;
            while j < c.len() && c[j].is_whitespace() {
                j += 1;
            }
            // §5.5 IntersectionOp: the space between two references.
            if was_reference && reference(&c, j).is_some() {
                out.push('!');
            } else {
                out.extend(&c[i..j]);
                after_reference = was_reference;
            }
            i = j;
            continue;
        }
        if let Some((r, end)) = reference(&c, i) {
            out.push_str(&r);
            after_reference = true;
            i = end;
            continue;
        }
        if is_word(ch) {
            let mut j = i;
            while j < c.len() && is_word(c[j]) {
                j += 1;
            }
            let word: String = c[i..j].iter().collect();
            i = j;
            match c.get(j) {
                Some('(') => {
                    out.push_str(&function_to(&word));
                    out.push('(');
                    nest.push(Nest::Call);
                    i += 1;
                }
                Some('[') => {
                    out.push_str(&word);
                    let end = group_end(&c, j);
                    structured(&c[j..end], ',', ';', &mut out);
                    after_reference = true;
                    i = end;
                }
                // The names `LET` and `LAMBDA` declare ([MS-XLSX] §2.2.2).
                _ => out.push_str(without(&word, "_xlpm.").unwrap_or(&word)),
            }
            continue;
        }
        match ch {
            '\'' => {
                let end = quoted_end(&c, i, '\'');
                out.extend(&c[i..end]);
                i = end;
                continue;
            }
            '(' => {
                // A call of what a call returned: LAMBDA(…)(…).
                let call = i > 0 && c[i - 1] == ')';
                nest.push(if call { Nest::Call } else { Nest::Group });
                out.push(ch);
            }
            '{' => {
                nest.push(Nest::Array);
                out.push(ch);
            }
            ')' | '}' => {
                nest.pop();
                out.push(ch);
            }
            ',' if nest.last() == Some(&Nest::Group) => out.push('~'),
            ',' => out.push(';'),
            ';' if nest.last() == Some(&Nest::Array) => out.push('|'),
            _ => out.push(ch),
        }
        i += 1;
    }
    out
}

/// One end of a bracketed reference: `Sheet.A1` → the sheet (as written) and the address.
fn locator(c: &[char]) -> Option<(Option<String>, String)> {
    let c = c
        .strip_prefix(&['$'])
        .filter(|r| r.contains(&'.'))
        .unwrap_or(c);
    let end = if c.first() == Some(&'\'') {
        quoted_end(c, 0, '\'')
    } else {
        c.iter().rposition(|x| *x == '.')?
    };
    let address: String = c.get(end..)?.iter().collect();
    let address = address.strip_prefix('.')?.to_owned();
    let sheet: String = c[..end].iter().collect();
    cell_parts(&address)?;
    Some(((!sheet.is_empty()).then_some(sheet), address))
}

/// The inside of `[…]` (§5.8) as an A1 reference; `None` for one into another file.
fn from_reference(c: &[char]) -> Option<String> {
    let text: String = c.iter().collect();
    if text.ends_with("#REF!") {
        return Some("#REF!".to_owned());
    }
    if c.first() == Some(&'\'') && c.get(quoted_end(c, 0, '\'')) == Some(&'#') {
        return None;
    }
    // The colon outside of quotes.
    let mut at = 0;
    while at < c.len() && c[at] != ':' {
        at = if c[at] == '\'' {
            quoted_end(c, at, '\'')
        } else {
            at + 1
        };
    }
    let (sheet, a) = locator(&c[..at.min(c.len())])?;
    let second = match c.get(at + 1..) {
        Some(rest) if !rest.is_empty() => Some(locator(rest)?),
        _ => None,
    };
    let mut out = String::new();
    let last = second.as_ref().and_then(|(s, _)| s.clone());
    match (sheet, last) {
        (Some(s), Some(l)) if unquote(&s) != unquote(&l) => {
            let (s, l) = (unquote(&s), unquote(&l));
            let both = format!("{s}:{l}");
            if needs_quotes(&s) || needs_quotes(&l) {
                out.push_str(&format!("'{}'!", both.replace('\'', "''")));
            } else {
                out.push_str(&format!("{both}!"));
            }
        }
        (Some(s), _) => {
            if s.starts_with('\'') || !needs_quotes(&s) {
                out.push_str(&s);
            } else {
                out.push_str(&format!("'{s}'"));
            }
            out.push('!');
        }
        (None, _) => {}
    }
    match second {
        // A 3-D reference to one cell of every sheet.
        Some((Some(_), b)) if b == a => out.push_str(&a),
        Some((_, b)) => out.push_str(&format!("{a}:{b}")),
        None => out.push_str(&a),
    }
    Some(out)
}

/// Whether an OpenFormula expression has neither a table reference (`T[[#This Row];[Col]]`)
/// nor a reference to a workbook known by its number only (`['1'#'S'.A1]`; the source is an
/// IRI, ODF 1.3 Part 4 §5.8): nothing another application could not compute.
pub(crate) fn is_portable(f: &str) -> bool {
    let c: Vec<char> = f.chars().collect();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            q @ ('"' | '\'') => {
                let end = quoted_end(&c, i, q).max(i + 1);
                let inside = c.get(i + 1..end - 1).unwrap_or_default();
                if q == '\''
                    && c.get(end) == Some(&'#')
                    && !inside.is_empty()
                    && inside.iter().all(char::is_ascii_digit)
                {
                    return false;
                }
                i = end;
            }
            '[' => {
                let after_name = i > 0 && is_word(c[i - 1]);
                if after_name || matches!(c.get(i + 1), Some('[' | '#')) {
                    return false;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    true
}

/// `of:=…` (or a formula in another known namespace) → A1 text without `=`.
/// `None` for formulas in an unknown syntax and for those that read other files.
pub fn from_openformula(f: &str) -> Option<String> {
    let body = f
        .strip_prefix("of:=")
        .or_else(|| f.strip_prefix("oooc:="))
        .or_else(|| f.strip_prefix('='))?;
    let c: Vec<char> = body.chars().collect();
    let mut out = String::new();
    let mut arrays = 0_usize;
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        match ch {
            '"' => {
                let end = quoted_end(&c, i, '"');
                out.extend(&c[i..end]);
                i = end;
                continue;
            }
            '#' => {
                if let Some(end) = error_end(&c, i) {
                    out.extend(&c[i..end]);
                    i = end;
                    continue;
                }
                out.push(ch);
            }
            '\'' => {
                // §5.11: `'Sheet'.Name`; a source (`'…'#Name`) reads another file.
                let end = quoted_end(&c, i, '\'');
                let name: String = c[i..end].iter().collect();
                i = end;
                match c.get(end) {
                    Some('#') => return None,
                    Some('.') => {
                        if needs_quotes(&unquote(&name)) {
                            out.push_str(&name);
                        } else {
                            out.push_str(&unquote(&name));
                        }
                        out.push('!');
                        i += 1;
                    }
                    _ => out.push_str(&name),
                }
                continue;
            }
            '{' => {
                arrays += 1;
                out.push(ch);
            }
            '}' => {
                arrays = arrays.saturating_sub(1);
                out.push(ch);
            }
            ';' | '~' => out.push(','),
            '|' if arrays > 0 => out.push(';'),
            '!' => out.push(' '),
            '[' => {
                let mut end = i + 1;
                while end < c.len() && c[end] != ']' {
                    end = if c[end] == '\'' {
                        quoted_end(&c, end, '\'')
                    } else {
                        end + 1
                    };
                }
                if end >= c.len() {
                    return None;
                }
                out.push_str(&from_reference(&c[i + 1..end])?);
                i = end + 1;
                continue;
            }
            _ if is_word(ch) => {
                let mut j = i;
                while j < c.len() && is_word(c[j]) {
                    j += 1;
                }
                let word: String = c[i..j].iter().collect();
                i = j;
                match c.get(j) {
                    Some('(') => out.push_str(&function_from(&word)),
                    Some('[') => {
                        out.push_str(&word);
                        let end = group_end(&c, j);
                        structured(&c[j..end], ';', ',', &mut out);
                        i = end;
                    }
                    // §5.11: `$$` marks a name.
                    _ => out.push_str(word.strip_prefix("$$").unwrap_or(&word)),
                }
                continue;
            }
            _ => out.push(ch),
        }
        i += 1;
    }
    Some(parameters(&out))
}

/// Puts back the mark of the names `LET` and `LAMBDA` declare (`_xlpm.x`, [MS-XLSX] §2.2.2).
fn parameters(f: &str) -> String {
    if !f.contains("_xlfn.LET(") && !f.contains("_xlfn.LAMBDA(") {
        return f.to_owned();
    }
    let c: Vec<char> = f.chars().collect();
    // The words outside of strings and quoted names: start, end.
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut names = std::collections::HashSet::new();
    // The calls around: how many arguments apart the names of a `LET` (2) or a `LAMBDA` (1)
    // are, 0 for others; the argument.
    let mut calls: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            q @ ('"' | '\'') => {
                i = quoted_end(&c, i, q);
                continue;
            }
            '(' | '{' => calls.push((0, 0)),
            ')' | '}' => {
                calls.pop();
            }
            ',' => {
                if let Some(k) = calls.last_mut() {
                    k.1 += 1;
                }
            }
            x if is_word(x) => {
                let mut j = i;
                while j < c.len() && is_word(c[j]) {
                    j += 1;
                }
                let word: String = c[i..j].iter().collect();
                match word.as_str() {
                    "_xlfn.LET" | "_xlfn.LAMBDA" if c.get(j) == Some(&'(') => {
                        calls.push((if word == "_xlfn.LET" { 2 } else { 1 }, 0));
                        j += 1;
                    }
                    _ => {
                        // An argument that is a word and has another one after it.
                        let before = c[..i].iter().rfind(|x| !x.is_whitespace());
                        let after = c[j..].iter().find(|x| !x.is_whitespace());
                        let alone = matches!(before, Some('(' | ',')) && after == Some(&',');
                        if alone && calls.last().is_some_and(|k| k.0 > 0 && k.1 % k.0 == 0) {
                            names.insert(word.to_uppercase());
                        }
                        words.push((i, j));
                    }
                }
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    let mut out = String::with_capacity(f.len() + 16);
    let mut at = 0;
    for (a, b) in words {
        let word: String = c[a..b].iter().collect();
        out.extend(&c[at..a]);
        if names.contains(&word.to_uppercase()) && c.get(b) != Some(&'!') {
            out.push_str("_xlpm.");
        }
        out.push_str(&word);
        at = b;
    }
    out.extend(&c[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a1_and_openformula_round_trip() {
        for (a1, of) in [
            ("SUM(A1:B2)", "of:=SUM([.A1:.B2])"),
            ("A1*2+$B$3", "of:=[.A1]*2+[.$B$3]"),
            ("IF(C1>500,D1,\"a,b\")", "of:=IF([.C1]>500;[.D1];\"a,b\")"),
            (
                "Sheet2!A1+'Bảng 1'!B2:C3",
                "of:=[Sheet2.A1]+['Bảng 1'.B2:.C3]",
            ),
            (
                "VLOOKUP(5,$A$1:$B$1000,2,FALSE)",
                "of:=VLOOKUP(5;[.$A$1:.$B$1000];2;FALSE)",
            ),
            ("LOG10(100)+Rate", "of:=LOG10(100)+Rate"),
        ] {
            assert_eq!(to_openformula(a1), of, "{a1}");
            assert_eq!(from_openformula(of).as_deref(), Some(a1), "{of}");
        }
        assert_eq!(from_openformula("msoxl:=A1"), None);
        assert_eq!(
            from_openformula("of:=[$Sheet1.A1]").as_deref(),
            Some("Sheet1!A1")
        );
    }

    #[test]
    fn everything_of_the_syntax_round_trips() {
        for (a1, of) in [
            // §5.8 whole columns and rows.
            ("SUM(A:A,$B:C)", "of:=SUM([.A:.A];[.$B:.C])"),
            ("SUM(1:3)+Tong!$4:$4", "of:=SUM([.1:.3])+[Tong.$4:.$4]"),
            // §5.8 cuboids.
            ("SUM(Thu:Chi!B2:C3)", "of:=SUM([Thu.B2:Chi.C3])"),
            ("SUM('Q 1:Q 3'!B2)", "of:=SUM(['Q 1'.B2:'Q 3'.B2])"),
            // §5.13 inline arrays.
            ("SUM(A1:A2*{1;2})", "of:=SUM([.A1:.A2]*{1|2})"),
            ("{1,2;\"a;b\",-3}", "of:={1;2|\"a;b\";-3}"),
            // §5.5 union and intersection.
            ("AREAS((A1:B2,D4))", "of:=AREAS(([.A1:.B2]~[.D4]))"),
            ("SUM(A1:C3 B2:D4)", "of:=SUM([.A1:.C3]![.B2:.D4])"),
            (
                "IF( A1 > 2, (B1 + 1) * 2, 0 )",
                "of:=IF( [.A1] > 2; ([.B1] + 1) * 2; 0 )",
            ),
            // §5.11 a name of a sheet.
            ("'Sổ 2'!NoiBo+Tong!Ten", "of:='Sổ 2'.NoiBo+'Tong'.Ten"),
            // §5.12 errors.
            ("IFERROR(#N/A,#REF!)", "of:=IFERROR(#N/A;#REF!)"),
            // References to tables.
            ("Hang[[#This Row],[Mã]]*2", "of:=Hang[[#This Row];[Mã]]*2"),
            (
                "SUM(Hang[Số lượng, đã bán])",
                "of:=SUM(Hang[Số lượng, đã bán])",
            ),
            // §5.7 functions.
            (
                "_xlfn.CONCAT(A1,\"x\")",
                "of:=COM.MICROSOFT.CONCAT([.A1];\"x\")",
            ),
            (
                "_xlfn._xlws.SORT(A1:A9)",
                "of:=COM.MICROSOFT.SORT([.A1:.A9])",
            ),
            (
                "_xlfn.XOR(A1,B1)+_xlfn.SHEET()",
                "of:=XOR([.A1];[.B1])+SHEET()",
            ),
            ("_xlfn.FORMULATEXT(A1)", "of:=FORMULA([.A1])"),
            (
                "FDIST(1,2,3)+NORMSDIST(0)",
                "of:=LEGACY.FDIST(1;2;3)+LEGACY.NORMSDIST(0)",
            ),
            ("CUBEVALUE(\"k\")", "of:=COM.MICROSOFT.CUBEVALUE(\"k\")"),
            (
                "_xlfn.LET(_xlpm.x,A1,_xlpm.y,Rate,_xlpm.x+_xlpm.y)",
                "of:=COM.MICROSOFT.LET(x;[.A1];y;Rate;x+y)",
            ),
            (
                "_xlfn.LAMBDA(_xlpm.a, _xlpm.b,_xlpm.a+_xlpm.b)(1,2)",
                "of:=COM.MICROSOFT.LAMBDA(a; b;a+b)(1;2)",
            ),
        ] {
            assert_eq!(to_openformula(a1), of, "{a1}");
            assert_eq!(from_openformula(of).as_deref(), Some(a1), "{of}");
        }
    }

    /// A reference into another workbook has its source (§5.8); which file it is the formula
    /// text does not say, so the reader keeps the value alone.
    #[test]
    fn references_to_other_workbooks_have_a_source() {
        for (a1, of) in [
            ("'[1]Bảng giá'!B2*2", "of:=['1'#'Bảng giá'.B2]*2"),
            ("SUM([12]S!A1:B2)", "of:=SUM(['12'#S.A1:.B2])"),
            ("[1]!Ten", "of:='1'#Ten"),
        ] {
            assert_eq!(to_openformula(a1), of);
            assert_eq!(from_openformula(of), None);
        }
        assert_eq!(from_openformula("of:=['file:///b.ods'#$Sheet1.A1]"), None);
    }

    #[test]
    fn references_of_other_producers_are_read() {
        for (of, a1) in [
            ("of:=[$'Bảng ]1'.$A$1:.B2]", "'Bảng ]1'!$A$1:B2"),
            ("of:=[Sheet1.A1:Sheet1.B2]", "Sheet1!A1:B2"),
            ("of:=[Bảng-1.A1]", "'Bảng-1'!A1"),
            ("of:=[$Sheet1.#REF!]+[#REF!]", "#REF!+#REF!"),
            ("of:=$$Rate*2", "Rate*2"),
        ] {
            assert_eq!(from_openformula(of).as_deref(), Some(a1), "{of}");
        }
        assert_eq!(from_openformula("of:=[.A1"), None);
    }

    /// Whatever the text, neither direction fails.
    #[test]
    fn broken_formulas_are_carried() {
        for f in [
            "'", "'a", "[", "[1", "[1]", "A1:", "'S'!", "T[[a", "T['", "{", "))", "#", "\"", "S!(",
            "''!A1",
        ] {
            let of = to_openformula(f);
            let _ = from_openformula(&of);
            let _ = from_openformula(&format!("of:={f}"));
        }
    }
}
