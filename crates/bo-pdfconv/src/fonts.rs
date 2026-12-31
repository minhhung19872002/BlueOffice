//! Font names of PDF files as Office knows them.

/// Families whose PostScript name is not simply the name without spaces.
const KNOWN: &[(&str, &str)] = &[
    ("timesnewroman", "Times New Roman"),
    ("times", "Times New Roman"),
    ("tinos", "Times New Roman"),
    ("cmr", "Times New Roman"),
    ("nimbusrom", "Times New Roman"),
    ("liberationserif", "Times New Roman"),
    ("arialnarrow", "Arial Narrow"),
    ("arialblack", "Arial Black"),
    ("arialunicode", "Arial Unicode MS"),
    ("arial", "Arial"),
    ("helvetica", "Arial"),
    ("arimo", "Arial"),
    ("liberationsans", "Arial"),
    ("nimbussan", "Arial"),
    ("sans", "Arial"),
    ("couriernew", "Courier New"),
    ("courier", "Courier New"),
    ("cousine", "Courier New"),
    ("liberationmono", "Courier New"),
    ("cmtt", "Courier New"),
    ("nimbusmon", "Courier New"),
    ("carlito", "Calibri"),
    ("caladea", "Cambria"),
    ("segoeui", "Segoe UI"),
    ("trebuchet", "Trebuchet MS"),
    ("bookantiqua", "Book Antiqua"),
    ("bookmanoldstyle", "Bookman Old Style"),
    ("centurygothic", "Century Gothic"),
    ("palatinolinotype", "Palatino Linotype"),
    ("comicsans", "Comic Sans MS"),
    ("lucidaconsole", "Lucida Console"),
    ("lucidasans", "Lucida Sans Unicode"),
    ("franklingothic", "Franklin Gothic Medium"),
    ("symbol", "Times New Roman"),
    ("wingdings", "Times New Roman"),
    ("zapfdingbats", "Times New Roman"),
];

/// The family name for a font name of a file.
pub(crate) fn family(name: &str) -> String {
    let key: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if let Some((_, n)) = KNOWN.iter().find(|(k, _)| key.starts_with(k)) {
        return (*n).to_owned();
    }
    let mut base = name;
    for tail in ["PSMT", "PS", "MT"] {
        base = base.strip_suffix(tail).unwrap_or(base);
    }
    // "OpenSans" → "Open Sans"; names with spaces and all capitals stay.
    let mut out = String::new();
    let mut before = ' ';
    for c in base.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    if out.trim().is_empty() {
        "Arial".into()
    } else {
        out
    }
}

/// Height of a line of single spacing, in ems.
pub(crate) fn line_height(family: &str) -> f32 {
    match family {
        "Calibri" => 1.22,
        "Cambria" => 1.172,
        "Segoe UI" => 1.33,
        "Verdana" => 1.215,
        "Tahoma" => 1.207,
        "Courier New" => 1.133,
        _ => 1.15,
    }
}
