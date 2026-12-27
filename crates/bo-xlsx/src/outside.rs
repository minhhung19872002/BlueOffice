//! Links to other workbooks (ECMA-376 Part 1, §18.14) and connections (§18.13) that the file
//! used when it was read and uses no more. They hold paths, addresses and the values last read
//! from other files, so they go when the last formula, name, chart or query table that uses
//! them is deleted. Black-box: Excel drops such a link at the next save and numbers the others
//! anew; it drops the connection of a query table together with its sheet.

use crate::extlink::reference_ids;
use crate::Result;
use bo_opc::{resolve_target, Package, TargetMode};
use std::collections::BTreeSet;
use std::ops::Range;

/// Parts whose text is no formula, or that are the other end of the link.
const NO_FORMULAS: &[&str] = &[
    "/sharedStrings",
    "/styles",
    "/theme/",
    "/comments",
    "/threadedComments/",
    "/persons/",
    "/externalLinks/",
    "/connections",
];

/// The parts of the workbook that can name a link or a connection.
fn users(pkg: &Package) -> impl Iterator<Item = (&str, &str)> {
    (pkg.parts().iter())
        .filter(|p| p.name.starts_with("/xl/") && p.name.ends_with(".xml"))
        .filter(|p| !NO_FORMULAS.iter().any(|n| p.name.contains(n)))
        .filter_map(|p| Some((p.name.as_str(), std::str::from_utf8(&p.data).ok()?)))
}

/// Whether what stands before a `[n]` (at `at`) leaves it the start of a reference: not in the
/// text of a cell or shape and not in a string of a formula.
fn in_formula(xml: &str, at: usize) -> bool {
    let Some(open) = xml[..at].rfind('<') else {
        return false;
    };
    let Some(end) = xml[open..at].find('>') else {
        // The value of an attribute (a macro, a linked cell).
        return true;
    };
    let tag = &xml[open + 1..open + end];
    let name = tag.split_whitespace().next().unwrap_or_default();
    if matches!(name.rsplit(':').next(), Some("t" | "v")) {
        return false;
    }
    let before = &xml[open + end + 1..at];
    let (mut string, mut sheet) = (false, false);
    let mut i = 0;
    while let Some(c) = before[i..].chars().next() {
        let rest = &before[i..];
        let (what, len) = if rest.starts_with("&quot;") {
            ('"', 6)
        } else if rest.starts_with("&apos;") {
            ('\'', 6)
        } else {
            (c, c.len_utf8())
        };
        match what {
            '"' if !sheet => string = !string,
            '\'' if !string => sheet = !sheet,
            _ => {}
        }
        i += len;
    }
    !string
}

/// Whether `rest`, what stands behind `[n]`, goes on as `Sheet!`, `First:Last!` or `!`.
fn names_a_sheet(rest: &str, quoted: bool) -> bool {
    if !quoted {
        let end = rest
            .find(|c: char| c == '!' || c.is_whitespace() || "[]*?/\\<>\"'&+-^=(),;{}".contains(c));
        return end.is_some_and(|e| rest[e..].starts_with('!'));
    }
    let mut rest = rest;
    loop {
        let raw = rest.find('\'').map(|i| (i, 1));
        let escaped = rest.find("&apos;").map(|i| (i, 6));
        let Some((i, len)) = raw.into_iter().chain(escaped).min() else {
            return false;
        };
        if rest[..i].contains(['[', ']', '<', '>', '"']) {
            return false;
        }
        rest = &rest[i + len..];
        if rest.starts_with('!') {
            return true;
        }
        // A doubled apostrophe is one of the name.
        let Some(r) = (rest.strip_prefix('\'')).or_else(|| rest.strip_prefix("&apos;")) else {
            return false;
        };
        rest = r;
    }
}

/// The numbers of links in the formulas of a part, with their places.
fn numbers(xml: &str) -> Vec<(Range<usize>, usize)> {
    let mut out = Vec::new();
    for (i, _) in xml.match_indices('[') {
        let rest = &xml[i + 1..];
        let len = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(n) = rest[..len].parse::<usize>() else {
            continue;
        };
        let Some(after) = rest[len..].strip_prefix(']') else {
            continue;
        };
        let before = &xml[..i];
        let quoted = before.ends_with('\'') || before.ends_with("&apos;");
        // `Table[1]` and `Table[[1]]` name columns.
        let column = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']');
        if !before.ends_with(column) && names_a_sheet(after, quoted) && in_formula(xml, i) {
            out.push((i + 1..i + 1 + len, n));
        }
    }
    out
}

/// One `externalReference` of the workbook (§18.2.8).
struct Link {
    id: String,
    part: String,
}

fn links(pkg: &Package, workbook: &str) -> Result<Vec<Link>> {
    let Some(xml) = pkg.part(workbook).map(|p| String::from_utf8_lossy(&p.data)) else {
        return Ok(Vec::new());
    };
    let ids = reference_ids(&xml);
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rels = pkg.relationships(workbook)?;
    let part = |id: &String| {
        let r = rels.iter().find(|r| r.id == *id);
        r.map_or_else(String::new, |r| resolve_target(workbook, &r.target))
    };
    Ok((ids.iter())
        .map(|id| Link {
            id: id.clone(),
            part: part(id),
        })
        .collect())
}

/// The value of attribute `name` in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[at..].split('"').next()
}

/// The `connection` elements of the connections part: id, name and place.
fn connections(xml: &str) -> Vec<(String, String, Range<usize>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find("connection ").map(|i| at + i) {
        at = i + 1;
        // The start tag, with or without a prefix; not that of an extension.
        let Some(open) = xml[..i].rfind('<') else {
            continue;
        };
        let prefix = &xml[open + 1..i];
        if !(prefix.is_empty() || prefix.ends_with(':') && !prefix.starts_with("x15")) {
            continue;
        }
        let Some(end) = xml[i..].find('>').map(|e| i + e + 1) else {
            break;
        };
        let tag = &xml[open..end];
        let to = if tag.ends_with("/>") {
            end
        } else {
            let close = format!("</{prefix}connection>");
            let Some(c) = xml[end..].find(&close) else {
                break;
            };
            end + c + close.len()
        };
        if let Some(id) = attribute(tag, "id") {
            let name = attribute(tag, "name").unwrap_or_default();
            out.push((id.to_owned(), name.to_owned(), open..to));
        }
        at = to;
    }
    out
}

fn connections_part(pkg: &Package, workbook: &str) -> Result<Option<(String, String)>> {
    let rels = pkg.relationships(workbook)?;
    let rel = (rels.iter())
        .find(|r| r.mode == TargetMode::Internal && r.rel_type.ends_with("/connections"));
    Ok(rel.and_then(|r| {
        let name = resolve_target(workbook, &r.target);
        let xml = String::from_utf8(pkg.part(&name)?.data.clone()).ok()?;
        Some((name, xml))
    }))
}

/// Whether a query table, pivot cache, table or XML map takes its data from connection `id`,
/// or a cube function names it.
fn connected(pkg: &Package, id: &str, name: &str) -> bool {
    let ids = [
        format!(" connectionId=\"{id}\""),
        format!(" ConnectionID=\"{id}\""),
    ];
    let names = [format!("\"{name}\""), format!("&quot;{name}&quot;")];
    users(pkg).any(|(part, xml)| {
        ids.iter().any(|i| xml.contains(i))
            || !part.starts_with("/xl/queryTables/")
                && !name.is_empty()
                && names.iter().any(|n| xml.contains(n))
    })
}

/// What [`leave_out`] has to know of the package as it was read: links nothing uses and
/// connections something uses.
pub(crate) fn note(pkg: &Package, workbook: &str) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    let links = links(pkg, workbook)?;
    if !links.is_empty() {
        let used = used(pkg);
        for (i, l) in links.iter().enumerate() {
            if !used.contains(&(i + 1)) {
                out.insert(format!("link:{}", l.part));
            }
        }
    }
    if let Some((_, xml)) = connections_part(pkg, workbook)? {
        for (id, name, _) in connections(&xml) {
            if connected(pkg, &id, &name) {
                out.insert(format!("connected:{id}"));
            }
        }
    }
    Ok(out)
}

fn used(pkg: &Package) -> BTreeSet<usize> {
    users(pkg)
        .flat_map(|(_, xml)| numbers(xml))
        .map(|(_, n)| n)
        .collect()
}

/// Remove `part`, its relationships and the relationship of the workbook to it.
fn remove(pkg: &mut Package, workbook: &str, part: &str) -> Result<()> {
    let mut rels = pkg.relationships(workbook)?;
    rels.retain(|r| r.mode == TargetMode::External || resolve_target(workbook, &r.target) != part);
    pkg.set_relationships(workbook, &rels);
    if let Some((dir, file)) = part.rsplit_once('/') {
        pkg.remove_part(&format!("{dir}/_rels/{file}.rels"));
    }
    pkg.remove_part(part);
    let mut ct = pkg.content_types()?;
    ct.overrides.retain(|(n, _)| n != part);
    pkg.set_content_types(&ct);
    Ok(())
}

/// Leave the links and connections out of `pkg` that were in use (`was`, see [`note`]) and are
/// not any more.
pub(crate) fn leave_out(was: &BTreeSet<String>, pkg: &mut Package, workbook: &str) -> Result<()> {
    let links = links(pkg, workbook)?;
    if !links.is_empty() {
        let used = used(pkg);
        let gone: Vec<usize> = (1..=links.len())
            .filter(|n| {
                let part = &links[n - 1].part;
                !used.contains(n)
                    && pkg.part(part).is_some()
                    && !was.contains(&format!("link:{part}"))
            })
            .collect();
        if !gone.is_empty() {
            drop_links(pkg, workbook, &links, &gone)?;
        }
    }
    let Some((part, xml)) = connections_part(pkg, workbook)? else {
        return Ok(());
    };
    let all = connections(&xml);
    let gone: Vec<&Range<usize>> = (all.iter())
        .filter(|(id, name, at)| {
            // A query of its own and the data model stay without a sheet that shows them.
            let own = [
                "blueoffice/2026/queries",
                "Microsoft.Mashup",
                "x15:connection",
            ];
            was.contains(&format!("connected:{id}"))
                && !own.iter().any(|o| xml[at.clone()].contains(o))
                && !connected(pkg, id, name)
        })
        .map(|c| &c.2)
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    if gone.len() == all.len() {
        return remove(pkg, workbook, &part);
    }
    let mut out = xml.clone();
    for at in gone.into_iter().rev() {
        out.replace_range(at.clone(), "");
    }
    pkg.put_part(&part, out.into_bytes());
    Ok(())
}

fn drop_links(pkg: &mut Package, workbook: &str, links: &[Link], gone: &[usize]) -> Result<()> {
    // The links after a removed one move up.
    let mut changed = Vec::new();
    for (part, xml) in users(pkg) {
        let mut out = xml.to_owned();
        for (at, n) in numbers(xml).into_iter().rev() {
            let before = gone.iter().filter(|g| **g < n).count();
            if before > 0 && n <= links.len() {
                out.replace_range(at, &(n - before).to_string());
            }
        }
        if part == workbook {
            for n in gone {
                out = without_reference(&out, &links[n - 1].id);
            }
        }
        if out != xml {
            changed.push((part.to_owned(), out));
        }
    }
    for (part, xml) in changed {
        pkg.put_part(&part, xml.into_bytes());
    }
    for n in gone {
        remove(pkg, workbook, &links[n - 1].part)?;
    }
    Ok(())
}

/// `workbook.xml` without the `externalReference` of relationship `id`, and without the list
/// when it is empty then.
fn without_reference(xml: &str, id: &str) -> String {
    let mut out = xml.to_owned();
    for (i, _) in xml.match_indices("externalReference ") {
        let (Some(open), Some(end)) = (xml[..i].rfind('<'), xml[i..].find('>')) else {
            continue;
        };
        let end = i + end + 1;
        if reference_ids(&xml[open..end]) != [id] {
            continue;
        }
        let prefix = &xml[open + 1..i];
        let close = format!("</{prefix}externalReference>");
        let more = (!xml[open..end].ends_with("/>") && xml[end..].starts_with(&close))
            .then_some(close.len());
        out.replace_range(open..end + more.unwrap_or(0), "");
        break;
    }
    if !reference_ids(&out).is_empty() {
        return out;
    }
    let start = (out.find("externalReferences")).and_then(|i| out[..i].rfind('<'));
    let end = (out.rfind("externalReferences")).and_then(|i| Some(i + out[i..].find('>')? + 1));
    if let (Some(a), Some(b)) = (start, end) {
        out.replace_range(a..b, "");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(xml: &str) -> Vec<usize> {
        numbers(xml).into_iter().map(|(_, n)| n).collect()
    }

    #[test]
    fn numbers_of_links_in_formulas() {
        for (xml, want) in [
            ("<f>[1]S!A1+[12]T!B2</f>", vec![1, 12]),
            ("<f>&apos;[2]Bảng giá&apos;!B2*2</f>", vec![2]),
            ("<f>'[3]It''s'!B2</f>", vec![3]),
            ("<f>SUM([1]A:B!A1)</f>", vec![1]),
            ("<definedName name=\"n\">[4]!Total</definedName>", vec![4]),
            (
                "<sp macro=\"[5]!Run\" textlink=\"'[6]a b'!$A$1\">",
                vec![5, 6],
            ),
            // Columns of a table, texts and strings.
            ("<f>Table1[1]+S!A1</f>", vec![]),
            ("<f>SUM(Table1[[#All],[1]])+S!A1</f>", vec![]),
            ("<t>[1]S!A1</t>", vec![]),
            ("<f>\"[1]S!A1\"&amp;[2]S!A1</f>", vec![2]),
            ("<f>&quot;[1]S!A1&quot;</f>", vec![]),
        ] {
            assert_eq!(of(xml), want, "{xml}");
        }
    }

    #[test]
    fn the_list_of_references_without_one() {
        let xml = "<w><externalReferences><externalReference r:id=\"a\"/><externalReference r:id=\"b\"/></externalReferences><x/></w>";
        let one = without_reference(xml, "a");
        assert_eq!(
            one,
            "<w><externalReferences><externalReference r:id=\"b\"/></externalReferences><x/></w>"
        );
        assert_eq!(without_reference(&one, "b"), "<w><x/></w>");
    }

    #[test]
    fn connections_of_a_part() {
        let xml = "<connections><connection id=\"1\" name=\"a\"><textPr/></connection><connection id=\"3\" name=\"b\"/></connections>";
        let all: Vec<(String, String, String)> = (connections(xml).into_iter())
            .map(|(i, n, at)| (i, n, xml[at].to_owned()))
            .collect();
        assert_eq!(all.len(), 2);
        assert_eq!(
            all[0].2,
            "<connection id=\"1\" name=\"a\"><textPr/></connection>"
        );
        assert_eq!((all[1].0.as_str(), all[1].1.as_str()), ("3", "b"));
    }
}
