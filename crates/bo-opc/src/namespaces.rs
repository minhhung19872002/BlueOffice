//! Namespace prefixes of a part that is written.
//!
//! Markup kept from one part may land in another (pasted cells, shapes and paragraphs, copied
//! sheets) whose root does not declare the prefixes it uses. Such a part is not namespace
//! well-formed (Namespaces in XML 1.0, §5) and the whole file is refused.
//! [`Package::write`](crate::Package::write) runs [`complete`] over every part.

use crate::xml::XmlReader;
use quick_xml::events::{BytesStart, Event};
use std::borrow::Cow;

const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// Prefixes in common use and their namespaces ([MS-XLSX], [MS-DOCX], [MS-PPTX], [MS-ODRAWXML]
/// §2.2 and ECMA-376 Part 1, Annex A).
const KNOWN: &[(&str, &str)] = &[
    ("mc", MC),
    (
        "r",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    ),
    (
        "m",
        "http://schemas.openxmlformats.org/officeDocument/2006/math",
    ),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
    (
        "x",
        "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
    ),
    ("w10", "urn:schemas-microsoft-com:office:word"),
    // DrawingML.
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    (
        "pic",
        "http://schemas.openxmlformats.org/drawingml/2006/picture",
    ),
    (
        "c",
        "http://schemas.openxmlformats.org/drawingml/2006/chart",
    ),
    (
        "dgm",
        "http://schemas.openxmlformats.org/drawingml/2006/diagram",
    ),
    (
        "xdr",
        "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing",
    ),
    (
        "wp",
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    ),
    (
        "dsp",
        "http://schemas.microsoft.com/office/drawing/2008/diagram",
    ),
    (
        "a14",
        "http://schemas.microsoft.com/office/drawing/2010/main",
    ),
    (
        "a15",
        "http://schemas.microsoft.com/office/drawing/2012/main",
    ),
    (
        "a16",
        "http://schemas.microsoft.com/office/drawing/2014/main",
    ),
    (
        "asvg",
        "http://schemas.microsoft.com/office/drawing/2016/SVG/main",
    ),
    (
        "adec",
        "http://schemas.microsoft.com/office/drawing/2017/decorative",
    ),
    (
        "aink",
        "http://schemas.microsoft.com/office/drawing/2016/ink",
    ),
    (
        "am3d",
        "http://schemas.microsoft.com/office/drawing/2017/model3d",
    ),
    (
        "ahyp",
        "http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor",
    ),
    (
        "c14",
        "http://schemas.microsoft.com/office/drawing/2007/8/2/chart",
    ),
    (
        "c15",
        "http://schemas.microsoft.com/office/drawing/2012/chart",
    ),
    (
        "c16",
        "http://schemas.microsoft.com/office/drawing/2014/chart",
    ),
    (
        "c16r2",
        "http://schemas.microsoft.com/office/drawing/2015/06/chart",
    ),
    (
        "cx",
        "http://schemas.microsoft.com/office/drawing/2014/chartex",
    ),
    // SpreadsheetML.
    (
        "x14",
        "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main",
    ),
    (
        "x14ac",
        "http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac",
    ),
    (
        "x12ac",
        "http://schemas.microsoft.com/office/spreadsheetml/2011/1/ac",
    ),
    (
        "x15",
        "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main",
    ),
    (
        "x15ac",
        "http://schemas.microsoft.com/office/spreadsheetml/2010/11/ac",
    ),
    (
        "x16",
        "http://schemas.microsoft.com/office/spreadsheetml/2014/11/main",
    ),
    (
        "x16r2",
        "http://schemas.microsoft.com/office/spreadsheetml/2015/02/main",
    ),
    ("xm", "http://schemas.microsoft.com/office/excel/2006/main"),
    (
        "xr",
        "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
    ),
    (
        "xr2",
        "http://schemas.microsoft.com/office/spreadsheetml/2015/revision2",
    ),
    (
        "xr3",
        "http://schemas.microsoft.com/office/spreadsheetml/2016/revision3",
    ),
    (
        "xr6",
        "http://schemas.microsoft.com/office/spreadsheetml/2016/revision6",
    ),
    (
        "xr10",
        "http://schemas.microsoft.com/office/spreadsheetml/2016/revision10",
    ),
    // WordprocessingML.
    (
        "w",
        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    ),
    (
        "wne",
        "http://schemas.microsoft.com/office/word/2006/wordml",
    ),
    (
        "w14",
        "http://schemas.microsoft.com/office/word/2010/wordml",
    ),
    (
        "w15",
        "http://schemas.microsoft.com/office/word/2012/wordml",
    ),
    (
        "w16",
        "http://schemas.microsoft.com/office/word/2018/wordml",
    ),
    (
        "w16cid",
        "http://schemas.microsoft.com/office/word/2016/wordml/cid",
    ),
    (
        "w16se",
        "http://schemas.microsoft.com/office/word/2015/wordml/symex",
    ),
    (
        "w16cex",
        "http://schemas.microsoft.com/office/word/2018/wordml/cex",
    ),
    (
        "w16sdtdh",
        "http://schemas.microsoft.com/office/word/2020/wordml/sdtdatahash",
    ),
    (
        "w16du",
        "http://schemas.microsoft.com/office/word/2023/wordml/word16du",
    ),
    (
        "wp14",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing",
    ),
    (
        "wps",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
    ),
    (
        "wpg",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup",
    ),
    (
        "wpc",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas",
    ),
    (
        "wpi",
        "http://schemas.microsoft.com/office/word/2010/wordprocessingInk",
    ),
    // PresentationML.
    (
        "p",
        "http://schemas.openxmlformats.org/presentationml/2006/main",
    ),
    (
        "p14",
        "http://schemas.microsoft.com/office/powerpoint/2010/main",
    ),
    (
        "p15",
        "http://schemas.microsoft.com/office/powerpoint/2012/main",
    ),
    (
        "p159",
        "http://schemas.microsoft.com/office/powerpoint/2015/09/main",
    ),
    // Parts of several programs.
    (
        "w16sdtfl",
        "http://schemas.microsoft.com/office/word/2024/wordml/sdtformatlock",
    ),
    (
        "mo",
        "http://schemas.microsoft.com/office/mac/office/2008/main",
    ),
    ("mv", "urn:schemas-microsoft-com:mac:vml"),
    (
        "cx1",
        "http://schemas.microsoft.com/office/drawing/2015/9/8/chartex",
    ),
    (
        "cx2",
        "http://schemas.microsoft.com/office/drawing/2015/10/21/chartex",
    ),
    (
        "cx3",
        "http://schemas.microsoft.com/office/drawing/2016/5/9/chartex",
    ),
    (
        "cx4",
        "http://schemas.microsoft.com/office/drawing/2016/5/10/chartex",
    ),
    (
        "cx5",
        "http://schemas.microsoft.com/office/drawing/2016/5/11/chartex",
    ),
    (
        "cx6",
        "http://schemas.microsoft.com/office/drawing/2016/5/12/chartex",
    ),
    (
        "cx7",
        "http://schemas.microsoft.com/office/drawing/2016/5/13/chartex",
    ),
    (
        "cx8",
        "http://schemas.microsoft.com/office/drawing/2016/5/14/chartex",
    ),
    (
        "c16r3",
        "http://schemas.microsoft.com/office/drawing/2017/03/chart",
    ),
    (
        "sle",
        "http://schemas.microsoft.com/office/drawing/2010/slicer",
    ),
    (
        "tsle",
        "http://schemas.microsoft.com/office/drawing/2012/timeslicer",
    ),
    ("oel", "http://schemas.microsoft.com/office/2019/extlst"),
    (
        "xlrd",
        "http://schemas.microsoft.com/office/spreadsheetml/2017/richdata",
    ),
    (
        "xda",
        "http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray",
    ),
    (
        "xfpb",
        "http://schemas.microsoft.com/office/spreadsheetml/2022/featurepropertybag",
    ),
    (
        "p166",
        "http://schemas.microsoft.com/office/powerpoint/2016/6/main",
    ),
    (
        "psez",
        "http://schemas.microsoft.com/office/powerpoint/2016/sectionzoom",
    ),
    (
        "pslz",
        "http://schemas.microsoft.com/office/powerpoint/2016/slidezoom",
    ),
    (
        "psuz",
        "http://schemas.microsoft.com/office/powerpoint/2016/summaryzoom",
    ),
    (
        "sl",
        "http://schemas.openxmlformats.org/schemaLibrary/2006/main",
    ),
    (
        "thm15",
        "http://schemas.microsoft.com/office/thememl/2012/main",
    ),
];

/// Extensions written among the elements of the standard: their prefix is listed in
/// `mc:Ignorable` (ECMA-376 Part 3, §10.1.1), or an older reader refuses the part.
const IGNORABLE: &[&str] = &[
    "x14ac", "x15ac", "xr", "xr2", "xr3", "xr6", "xr10", "x16r2", "wne", "w14", "w15", "w16",
    "w16cid", "w16se", "w16cex", "w16sdtdh", "w16du", "w16sdtfl", "wp14", "a14",
];

/// More prefixes than any program writes: such a part stays as it is.
const MAX_PREFIXES: usize = 1000;

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') || b >= 0x80
}

/// The start tag of the root element, without its `<` and `>`.
fn root_tag(xml: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    loop {
        at += xml.get(at..)?.find('<')?;
        let rest = &xml[at..];
        if rest.starts_with("<?") {
            at += rest.find("?>")? + 2;
        } else if rest.starts_with("<!--") {
            at += rest.find("-->")? + 3;
        } else if rest.starts_with("<!") {
            return None;
        } else {
            break;
        }
    }
    let mut quote = None;
    for (i, b) in xml.bytes().enumerate().skip(at + 1) {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if b == q => quote = None,
            (None, b'>') => {
                let end = if xml.as_bytes()[i - 1] == b'/' {
                    i - 1
                } else {
                    i
                };
                return Some((at + 1, end));
            }
            _ => {}
        }
    }
    None
}

/// A quick look without reading the XML: may a name have a prefix that the root does not
/// declare? Nearly every part answers no here.
fn suspicious(xml: &str, root: &str) -> bool {
    if xml.contains("Requires=") || xml.contains("Ignorable=") {
        return true;
    }
    let declared: Vec<&[u8]> = (root.split("xmlns:").skip(1))
        .filter_map(|s| s.split(['=', ' ']).next())
        .map(str::as_bytes)
        .chain([&b"xml"[..], b"xmlns"])
        .collect();
    if declared.len() > MAX_PREFIXES {
        return false;
    }
    let b = xml.as_bytes();
    let mut last: &[u8] = b"xml";
    let mut from = 0;
    while let Some(i) = b[from..].iter().position(|&c| c == b':').map(|i| from + i) {
        from = i + 1;
        let start = b[..i]
            .iter()
            .rposition(|&c| !is_name(c))
            .map_or(0, |p| p + 1);
        let prefix = &b[start..i];
        if start == 0 || prefix.is_empty() || prefix == last {
            continue;
        }
        let before = b[start - 1];
        let tag = before == b'<' || (before == b'/' && start > 1 && b[start - 2] == b'<');
        let attr = is_space(before) && {
            let end = b[from..].iter().position(|&c| !is_name(c));
            end.is_some_and(|n| n > 0 && b[from + n] == b'=')
        };
        if tag || attr {
            if !declared.contains(&prefix) {
                return true;
            }
            last = prefix;
        }
    }
    false
}

/// The prefixes that names, `Requires` and `Ignorable` of a part use where they are not
/// declared; `None` when it cannot be read. The second list has those of names only.
fn missing(xml: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    fn open(e: &BytesStart<'_>, scope: &mut Vec<String>, out: &mut (Vec<String>, Vec<String>)) {
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let attrs: Vec<(String, String)> = (e.attributes().with_checks(false).flatten())
            .map(|a| (text(a.key.as_ref()), text(&a.value)))
            .collect();
        let new = attrs.iter().filter_map(|a| a.0.strip_prefix("xmlns:"));
        scope.extend(new.map(str::to_owned));
        let mut check = |p: &str, name: bool| {
            if p == "xml" || p == "xmlns" || scope.iter().any(|s| s == p) {
                return;
            }
            if !out.0.iter().any(|s| s == p) {
                out.0.push(p.to_owned());
            }
            if name && !out.1.iter().any(|s| s == p) {
                out.1.push(p.to_owned());
            }
        };
        let element = text(e.name().as_ref());
        for n in std::iter::once(&element).chain(attrs.iter().map(|a| &a.0)) {
            if let Some((p, _)) = n.split_once(':') {
                check(p, true);
            }
        }
        for (k, v) in &attrs {
            let choice = k == "Requires" && element.ends_with(":Choice");
            if choice || k.ends_with(":Ignorable") {
                v.split_whitespace().for_each(|p| check(p, false));
            }
        }
    }
    let mut reader = XmlReader::new(xml, "");
    let (mut scope, mut depths) = (Vec::new(), Vec::new());
    let mut out = (Vec::new(), Vec::new());
    loop {
        if scope.len().max(out.0.len()) > MAX_PREFIXES {
            return None;
        }
        match reader.read().ok()? {
            Event::Start(e) => {
                depths.push(scope.len());
                open(&e, &mut scope, &mut out);
            }
            Event::Empty(e) => {
                let n = scope.len();
                open(&e, &mut scope, &mut out);
                scope.truncate(n);
            }
            Event::End(_) => scope.truncate(depths.pop()?),
            Event::Eof => return Some(out),
            _ => {}
        }
    }
}

/// The prefixes a part uses without declaring them.
#[must_use]
pub fn undeclared(xml: &[u8]) -> Vec<String> {
    missing(xml).map(|m| m.0).unwrap_or_default()
}

/// What the roots of the parts of a file say about a prefix: its namespace, and whether it is
/// listed in `mc:Ignorable`. `None` when none declares it or they do not agree.
#[must_use]
pub fn bound<'a>(parts: impl Iterator<Item = &'a [u8]>, prefix: &str) -> Option<(String, bool)> {
    let key = format!("xmlns:{prefix}");
    let mut found: Option<(String, bool)> = None;
    for data in parts {
        let Some((from, to)) = std::str::from_utf8(data).ok().and_then(root_tag) else {
            continue;
        };
        let tag = &data[from - 1..to];
        let closed = [tag, b"/>"].concat();
        let Ok(Event::Empty(e)) = XmlReader::new(&closed, "").read() else {
            continue;
        };
        let (mut ns, mut ignored) = (None, false);
        for a in e.attributes().with_checks(false).flatten() {
            let (k, v) = (a.key.as_ref(), String::from_utf8_lossy(&a.value));
            if k == key.as_bytes() {
                ns = Some(v.into_owned());
            } else if k.ends_with(b":Ignorable") {
                ignored = v.split_whitespace().any(|p| p == prefix);
            }
        }
        let Some(ns) = ns else { continue };
        match &mut found {
            Some((other, _)) if *other != ns => return None,
            Some((_, i)) => *i |= ignored,
            None => found = Some((ns, ignored)),
        }
    }
    found
}

/// Declares on the root of a part every prefix that is used where it is not declared: with the
/// namespace other parts of the file give it (`bound`), or else the usual one. Those of extensions
/// are listed in `mc:Ignorable`, but not when the file means another namespace than the usual one
/// and does not ignore it itself. A prefix nobody knows gets a namespace of its own, which readers
/// ignore. Other data than XML in UTF-8, and parts without a fault, stay as they are.
#[must_use]
pub fn complete<'a>(
    data: &'a [u8],
    bound: &dyn Fn(&str) -> Option<(String, bool)>,
) -> Cow<'a, [u8]> {
    let start = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    if start.iter().find(|b| !is_space(**b)) != Some(&b'<') {
        return Cow::Borrowed(data);
    }
    let Ok(xml) = std::str::from_utf8(data) else {
        return Cow::Borrowed(data);
    };
    let Some((from, to)) = root_tag(xml) else {
        return Cow::Borrowed(data);
    };
    let root = &xml[from..to];
    if !suspicious(xml, root) {
        return Cow::Borrowed(data);
    }
    let Some((all, names)) = missing(data) else {
        return Cow::Borrowed(data);
    };
    if all.is_empty() {
        return Cow::Borrowed(data);
    }
    let mut tag = root.to_owned();
    let mut ignored: Vec<&str> = Vec::new();
    for p in &all {
        let usual = KNOWN.iter().find(|k| k.0 == p).map(|k| k.1);
        let (ns, ignore) = match (bound(p), usual) {
            (Some((ns, listed)), _) if usual != Some(ns.as_str()) => (ns, listed),
            (_, Some(ns)) => (ns.to_owned(), IGNORABLE.contains(&p.as_str())),
            _ => (format!("urn:undeclared:{p}"), true),
        };
        tag.push_str(&format!(" xmlns:{p}=\"{ns}\""));
        if ignore && names.contains(p) {
            ignored.push(p);
        }
    }
    if !ignored.is_empty() {
        tag = with_ignorable(tag, &ignored);
    }
    Cow::Owned([&xml[..from], &tag, &xml[to..]].concat().into_bytes())
}

/// `tag` with `prefixes` in its `mc:Ignorable`.
fn with_ignorable(mut tag: String, prefixes: &[&str]) -> String {
    if let Some(i) = tag.find(":Ignorable=").map(|i| i + ":Ignorable=".len()) {
        let listed = tag[i + 1..].split(['"', '\'']).next().unwrap_or("");
        let new: Vec<&str> = (prefixes.iter().copied())
            .filter(|p| listed.split_whitespace().all(|l| l != *p))
            .collect();
        let end = i + 1 + listed.len();
        if !new.is_empty() {
            tag.insert_str(end, &format!(" {}", new.join(" ")));
        }
        return tag;
    }
    if !tag.contains("xmlns:mc=") {
        tag.push_str(&format!(" xmlns:mc=\"{MC}\""));
    }
    tag.push_str(&format!(" mc:Ignorable=\"{}\"", prefixes.join(" ")));
    tag
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn done(xml: &str) -> String {
        let out = String::from_utf8(complete(xml.as_bytes(), &|_| None).into_owned()).unwrap();
        assert!(undeclared(out.as_bytes()).is_empty(), "{out}");
        out
    }

    #[test]
    fn a_part_without_a_fault_stays() {
        for xml in [
            r#"<a xmlns="u" xmlns:r="v"><b r:id="1">see https://x y: A1:B2=C a:b</b></a>"#,
            r#"<?xml version="1.0"?><!-- a:b --><p:a xmlns:p="u"><q:b xmlns:q="v" q:c="1"/></p:a>"#,
            r#"<a><mc:AlternateContent xmlns:mc="m" xmlns:z="z"><mc:Choice Requires="z"/></mc:AlternateContent></a>"#,
            "not xml a:b",
            "<broken a:b='1'><c></broken>",
        ] {
            assert!(
                matches!(complete(xml.as_bytes(), &|_| None), Cow::Borrowed(_)),
                "{xml}"
            );
        }
    }

    #[test]
    fn prefixes_are_declared_and_ignored() {
        let out =
            done(r#"<worksheet xmlns="u"><b xr:uid="{1}"/><row x14ac:dyDescent="1"/></worksheet>"#);
        assert!(
            out.contains("revision\"") && out.contains("/2009/9/ac\""),
            "{out}"
        );
        assert!(out.contains(r#" mc:Ignorable="xr x14ac"><b"#), "{out}");
        // The list there is grows; an element of the standard is not ignored.
        let out =
            done(r#"<a xmlns:mc="m" xmlns:w14="w" mc:Ignorable="w14"><b xr:uid=""/><a:p/></a>"#);
        assert!(out.contains(r#"mc:Ignorable="w14 xr""#), "{out}");
        // Declared elsewhere is not declared here.
        let out = done(r#"<a><b xmlns:x14="n"><x14:c/></b><x14:c/></a>"#);
        assert!(out.starts_with("<a xmlns:x14=\"http"), "{out}");
    }

    #[test]
    fn lists_and_unknown_prefixes_are_declared() {
        let out = done(r#"<a xmlns:mc="m" mc:Ignorable="xr own"/>"#);
        assert!(out.contains("xmlns:xr=") && out.contains(r#"xmlns:own="urn:undeclared:own""#));
        let out = done(r#"<a xmlns:mc="m"><mc:Choice Requires="wps"/></a>"#);
        assert!(
            out.contains("wordprocessingShape") && !out.contains("Ignorable"),
            "{out}"
        );
        let out = done(r#"<a><own:b/></a>"#);
        assert!(out.contains(r#"mc:Ignorable="own""#), "{out}");
    }

    // A prefix that the file binds to a namespace of its own keeps that one.
    #[test]
    fn the_file_says_what_a_prefix_means() {
        let parts: [&[u8]; 3] = [
            br#"<?xml version="1.0"?><a xmlns:xr="urn:mine" xmlns:mc="m"><b/></a>"#,
            br#"<a xmlns:mc="m" xmlns:z="urn:z" mc:Ignorable="z"/>"#,
            b"\x89PNG",
        ];
        let of = |p: &str| bound(parts.into_iter(), p);
        assert_eq!(of("xr"), Some(("urn:mine".into(), false)));
        assert_eq!(of("z"), Some(("urn:z".into(), true)));
        assert_eq!(of("w14"), None);
        let out = complete(br#"<a xr:uid="1" z:b="2"/>"#, &of).into_owned();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains(r#"xmlns:xr="urn:mine""#), "{out}");
        assert!(out.contains(r#"mc:Ignorable="z""#), "{out}");
        let two: [&[u8]; 2] = [b"<a xmlns:q=\"1\"/>", b"<a xmlns:q=\"2\"/>"];
        assert_eq!(bound(two.into_iter(), "q"), None);
    }
}
