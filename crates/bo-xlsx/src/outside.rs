//! Links to other workbooks (ECMA-376 Part 1, §18.14) and connections (§18.13) that the file
//! used when it was read and uses no more. They hold paths, addresses and the values last read
//! from other files, so they go when the last formula, name, chart or query table that uses
//! them is deleted. Black-box: Excel drops such a link at the next save and numbers the others
//! anew; it drops the connection of a query table together with its sheet.

use crate::extlink::reference_ids;
use crate::Result;
use bo_model::sheet::{CellRange, CellRef, MAX_ROWS};
use bo_opc::{resolve_target, Package, TargetMode};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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

/// Where the `!` is when `rest`, what stands behind `[n]`, goes on as `Sheet!`, `First:Last!`
/// or `!`.
fn names_a_sheet(all: &str, quoted: bool) -> Option<usize> {
    if !quoted {
        let end = all
            .find(|c: char| c == '!' || c.is_whitespace() || "[]*?/\\<>\"'&+-^=(),;{}".contains(c));
        return end.filter(|e| all[*e..].starts_with('!'));
    }
    let mut rest = all;
    loop {
        let raw = rest.find('\'').map(|i| (i, 1));
        let escaped = rest.find("&apos;").map(|i| (i, 6));
        let (i, len) = raw.into_iter().chain(escaped).min()?;
        if rest[..i].contains(['[', ']', '<', '>', '"']) {
            return None;
        }
        rest = &rest[i + len..];
        if rest.starts_with('!') {
            return Some(all.len() - rest.len());
        }
        // A doubled apostrophe is one of the name.
        rest = (rest.strip_prefix('\'')).or_else(|| rest.strip_prefix("&apos;"))?;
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
        if !before.ends_with(column) && names_a_sheet(after, quoted).is_some() && in_formula(xml, i)
        {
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

/// Most cached values nothing reads that are kept in mind.
const MAX_UNREAD: usize = 100_000;

/// What [`leave_out`] has to know of the package as it was read: links and cached values nothing
/// uses, and connections something uses.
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
        let read = read(pkg);
        for (i, l) in links.iter().enumerate() {
            let xml = pkg
                .part(&l.part)
                .and_then(|p| std::str::from_utf8(&p.data).ok());
            let of = read.get(&(i + 1));
            let part = &l.part;
            match xml.zip(of).and_then(|(x, of)| unread(x, of)) {
                Some(list) if list.len() <= MAX_UNREAD => out.extend(
                    (list.into_iter()).map(|(s, cell, _)| format!("value:{part}|{s}|{cell}")),
                ),
                // Not to be told: all of them stay.
                _ => {
                    out.insert(format!("values:{part}"));
                }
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

/// The cells formulas read from one link: `None` when that cannot be told, else ranges by the
/// lower-case name of the sheet.
type Read = Option<HashMap<String, Vec<CellRange>>>;

/// The range at the start of `text`, `None` when something else stands there.
fn range_at(text: &str) -> Option<CellRange> {
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '$' | ':')));
    let (it, rest) = text.split_at(end.unwrap_or(text.len()));
    // A name, a function, or a spilled range goes on.
    if rest.starts_with(['#', '(', '.', '_', '!']) || rest.starts_with(|c: char| c.is_alphabetic())
    {
        return None;
    }
    if let Some(r) = CellRange::parse(it) {
        return Some(r);
    }
    // Whole columns or rows.
    let (a, b) = it.split_once(':')?;
    let row = |t: &str| t.trim_start_matches('$').parse::<u32>().is_ok();
    if row(a) && row(b) {
        CellRange::parse(&format!("A{a}:XFD{b}"))
    } else {
        CellRange::parse(&format!("{a}1:{b}{MAX_ROWS}"))
    }
}

/// How far a shared formula, whose text has position `at`, goes beyond its first cell.
fn shared(xml: &str, at: usize) -> (u32, u32) {
    let tag = xml[..at].rfind('<').map_or("", |open| &xml[open..at]);
    let tag = tag.split('>').next().unwrap_or_default();
    let of = attribute(tag, "t").filter(|t| *t == "shared");
    let range = of.and_then(|_| CellRange::parse(attribute(tag, "ref")?));
    range.map_or((0, 0), |r| (r.rows() - 1, r.cols() - 1))
}

/// What the formulas read from each link, by its number.
fn read(pkg: &Package) -> BTreeMap<usize, Read> {
    let mut out: BTreeMap<usize, Read> = BTreeMap::new();
    for (_, xml) in users(pkg) {
        for (at, n) in numbers(xml) {
            let entry = out.entry(n).or_insert_with(|| Some(HashMap::new()));
            let Some(sheets) = entry else {
                continue;
            };
            let after = &xml[at.end + 1..];
            let before = &xml[..at.start - 1];
            let quoted = before.ends_with('\'') || before.ends_with("&apos;");
            let found = names_a_sheet(after, quoted).and_then(|bang| {
                let name = bo_opc::xml::unescape(&after[..bang]);
                let name = if quoted {
                    name.strip_suffix('\'')?.replace("''", "'")
                } else {
                    name
                };
                let r = range_at(&after[bang + 1..])?;
                (!name.is_empty() && !name.contains(':')).then(|| (name.to_lowercase(), r))
            });
            let Some((name, mut r)) = found else {
                *entry = None;
                continue;
            };
            let (rows, cols) = shared(xml, at.start);
            r.last.row = r.last.row.saturating_add(rows);
            r.last.col = r.last.col.saturating_add(cols);
            let ranges = sheets.entry(name).or_default();
            if ranges.last() != Some(&r) {
                ranges.push(r);
            }
        }
    }
    out
}

/// The cached cells of a link part (§18.14.1 `cell`) that nothing in `read` reads: the index of
/// the sheet, the cell and its place in `xml`. `None` when it cannot be told.
fn unread(xml: &str, read: &Read) -> Option<Vec<(usize, CellRef, Range<usize>)>> {
    /// With more ranges than this every value stays: each cell is compared with each of them.
    const MAX_RANGES: usize = 500;
    let read = read.as_ref()?;
    let mut sheets: Vec<HashSet<CellRef>> = Vec::new();
    let mut ranges: Vec<Vec<CellRange>> = Vec::new();
    for (i, _) in xml.match_indices("sheetName ") {
        let tag = xml[i..].split('>').next()?;
        let name = bo_opc::xml::unescape(attribute(tag, "val")?).to_lowercase();
        let of = read.get(&name).map_or(&[][..], Vec::as_slice);
        sheets.push((of.iter().filter(|r| r.first == r.last).map(|r| r.first)).collect());
        let mut wide: Vec<CellRange> = of.iter().filter(|r| r.first != r.last).copied().collect();
        wide.sort_unstable_by_key(|r| (r.first, r.last));
        wide.dedup();
        if wide.len() > MAX_RANGES {
            return None;
        }
        ranges.push(wide);
    }
    let mut out = Vec::new();
    for (i, _) in xml.match_indices("sheetData ") {
        let open = xml[..i].rfind('<')?;
        let prefix = &xml[open + 1..i];
        let tag = xml[i..].split('>').next()?;
        if prefix.starts_with('/') || tag.ends_with('/') {
            continue;
        }
        let sheet: usize = attribute(tag, "sheetId")?.parse().ok()?;
        let (single, wide) = (sheets.get(sheet)?, &ranges[sheet]);
        let end = i + xml[i..].find(&format!("</{prefix}sheetData>"))?;
        let (start, close) = (format!("<{prefix}cell "), format!("</{prefix}cell>"));
        let mut at = i;
        while let Some(a) = xml[at..end].find(&start).map(|a| at + a) {
            let tag_end = a + xml[a..end].find('>')? + 1;
            let b = if xml[a..tag_end].ends_with("/>") {
                tag_end
            } else {
                tag_end + xml[tag_end..end].find(&close)? + close.len()
            };
            let cell = CellRef::parse(attribute(&xml[a..tag_end], "r")?)?;
            if !single.contains(&cell) && !wide.iter().any(|r| r.contains(cell)) {
                out.push((sheet, cell, a..b));
            }
            at = b;
        }
    }
    Some(out)
}

/// Remove the cached values that were read when the file was opened and are not any more.
fn drop_values(was: &BTreeSet<String>, pkg: &mut Package, workbook: &str) -> Result<()> {
    let links = links(pkg, workbook)?;
    if links.is_empty() {
        return Ok(());
    }
    let read = read(pkg);
    for (i, l) in links.iter().enumerate() {
        let part = &l.part;
        // Values of a link nothing uses belong to one that was unused before.
        let Some(of) = read
            .get(&(i + 1))
            .filter(|_| !was.contains(&format!("values:{part}")))
        else {
            continue;
        };
        let xml = pkg
            .part(part)
            .and_then(|p| std::str::from_utf8(&p.data).ok());
        let Some(gone) = xml.and_then(|x| unread(x, of)) else {
            continue;
        };
        let mut out = xml.unwrap_or_default().to_owned();
        let mut changed = false;
        for (sheet, cell, at) in gone.into_iter().rev() {
            if !was.contains(&format!("value:{part}|{sheet}|{cell}")) {
                out.replace_range(at, "");
                changed = true;
            }
        }
        if changed {
            pkg.put_part(part, without_empty_rows(&out).into_bytes());
        }
    }
    Ok(())
}

/// `xml` without `row` elements (§18.14.8) that have no cell.
fn without_empty_rows(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find("row ") {
        let (open, end) = (rest[..i].rfind('<'), rest[i..].find('>').map(|e| i + e + 1));
        let (Some(open), Some(end)) = (open, end) else {
            break;
        };
        let prefix = &rest[open + 1..i];
        let close = format!("</{prefix}row>");
        let named = prefix.is_empty() || prefix.ends_with(':') && !prefix.contains(['<', '>', ' ']);
        if named && !rest[..end].ends_with("/>") && rest[end..].starts_with(&close) {
            out.push_str(&rest[..open]);
            rest = &rest[end + close.len()..];
        } else {
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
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
        drop_values(was, pkg, workbook)?;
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
    fn ranges_formulas_read() {
        for (text, want) in [
            ("$B$2</definedName>", Some("B2")),
            ("B2:B3)", Some("B2:B3")),
            ("A:C,1)", Some("A1:C1048576")),
            ("$2:$3</f>", Some("A2:XFD3")),
            ("A1#</f>", None),
            ("Total</f>", None),
            ("A1.b</f>", None),
        ] {
            let got = range_at(text).map(|r| r.to_string());
            assert_eq!(got.as_deref(), want, "{text}");
        }
    }

    #[test]
    fn values_nothing_reads() {
        let xml = "<e><sheetNames><sheetName val=\"A b\"/><sheetName val=\"C\"/></sheetNames><sheetDataSet><sheetData sheetId=\"0\"><row r=\"1\"><cell r=\"A1\"><v>1</v></cell><cell r=\"B1\"/></row><row r=\"2\"><cell r=\"A2\"><v>2</v></cell></row></sheetData><sheetData sheetId=\"1\"/></sheetDataSet></e>";
        let one = CellRange::parse("A1").unwrap();
        let read = Some(HashMap::from([("a b".to_owned(), vec![one])]));
        let gone = unread(xml, &read).unwrap();
        let cells: Vec<String> = gone.iter().map(|g| g.1.to_string()).collect();
        assert_eq!(cells, ["B1", "A2"]);
        let mut out = xml.to_owned();
        for g in gone.into_iter().rev() {
            out.replace_range(g.2, "");
        }
        assert!(without_empty_rows(&out).contains(
            "<sheetData sheetId=\"0\"><row r=\"1\"><cell r=\"A1\"><v>1</v></cell></row></sheetData>"
        ));
        assert_eq!(unread(xml, &None), None);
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
