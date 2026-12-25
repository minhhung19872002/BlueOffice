//! Names of paragraph styles between OOXML (ECMA-376 Part 1, §17.7.4.9 name) and ODF 1.3
//! (Part 3, §16.2, §19 `style:name` and `style:display-name`).

use std::collections::HashSet;

/// Built-in names that differ between the formats only in their first letter.
const CAPITALISED: [&str; 3] = ["header", "footer", "caption"];

/// The heading level 1–9 of a style name ("heading 1", "Heading 1").
fn heading(name: &str) -> Option<u8> {
    let (word, n) = name.split_once(' ')?;
    let n: u8 = n.parse().ok()?;
    (word.eq_ignore_ascii_case("heading") && (1..=9).contains(&n)).then_some(n)
}

/// Whether the model name `name` is one of the document's own styles rather than a built-in one
/// (ECMA-376 Part 1, §17.7.4.17 `w:customStyle`).
pub(crate) fn is_custom(name: &str) -> bool {
    const BUILT_IN: [&str; 14] = [
        "Normal",
        "Title",
        "Subtitle",
        "Quote",
        "Body Text",
        "Plain Text",
        // Character styles.
        "Default Paragraph Font",
        "Strong",
        "Emphasis",
        "Subtle Emphasis",
        "Intense Emphasis",
        "Book Title",
        "Hyperlink",
        "FollowedHyperlink",
    ];
    let listed = [
        "List",
        "List Bullet",
        "List Number",
        "List Continue",
        "List Paragraph",
    ]
    .iter()
    .any(|l| {
        name.strip_prefix(l)
            .is_some_and(|n| n.is_empty() || n.len() == 2)
    });
    heading(name).is_none() && !listed && !BUILT_IN.contains(&name) && !CAPITALISED.contains(&name)
}

/// The name an ODF reader shows for the style `name` of the model.
pub(crate) fn display_name(name: &str) -> String {
    if let Some(n) = heading(name) {
        return format!("Heading {n}");
    }
    if CAPITALISED.contains(&name) {
        return name[..1].to_uppercase() + &name[1..];
    }
    name.to_owned()
}

/// The style name behind a `style:name` whose `_hex_` groups stand for other characters.
pub(crate) fn decoded(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some(i) = rest.find('_') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let c = tail.find('_').and_then(|j| {
            let c = u32::from_str_radix(&tail[..j], 16).ok()?;
            Some((char::from_u32(c)?, j))
        });
        if let Some((c, j)) = c {
            out.push(c);
            rest = &tail[j + 1..];
        } else {
            out.push('_');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// Model id and name of the common style `name` shown as `display`; `used` holds the ids taken.
pub(crate) fn model_name(
    name: &str,
    display: &str,
    used: &mut HashSet<String>,
) -> (String, String) {
    let (id, name) = if name == "Standard" {
        ("Normal".to_owned(), "Normal".to_owned())
    } else if let Some(n) = heading(display) {
        (format!("Heading{n}"), format!("heading {n}"))
    } else {
        let lower = display.to_lowercase();
        let name = if CAPITALISED.contains(&lower.as_str()) {
            lower
        } else {
            display.to_owned()
        };
        let id = display
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        (id, name)
    };
    let base = if id.is_empty() {
        "Style".to_owned()
    } else {
        id
    };
    let mut id = base.clone();
    let mut n = 1;
    while !used.insert(id.clone()) {
        id = format!("{base}{n}");
        n += 1;
    }
    (id, name)
}
