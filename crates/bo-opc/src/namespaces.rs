//! Namespace prefixes of a part that is written.
//!
//! Markup kept from one part may land in another (pasted cells, shapes and paragraphs, copied
//! sheets) whose root does not declare the prefixes it uses. Such a part is not namespace
//! well-formed (Namespaces in XML 1.0, §5) and the whole file is refused.
//! [`Package::write`](crate::Package::write) runs [`complete`] over every part, which also mends
//! `mc:Choice` elements without their `Requires` and the split of pies PowerPoint refuses.

use crate::xml::XmlReader;
use quick_xml::events::Event;
use std::borrow::Cow;
use std::fmt::Write as _;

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
    while let Some(i) = memchr::memchr(b':', &b[from..]).map(|i| from + i) {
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

/// Prefixes of a part that are declared where they are used, and those that are not.
struct Scan<'a> {
    /// Declared by the root: checked first, as nearly every name has one of these.
    root: Vec<&'a [u8]>,
    /// Declared further inside, with the depth of the element.
    inner: Vec<(usize, &'a [u8])>,
    depth: usize,
    /// Prefixes used where they are not declared, and those of them that names have.
    all: Vec<&'a [u8]>,
    names: Vec<&'a [u8]>,
    /// The prefix that was found last among those of the root.
    last: &'a [u8],
}

impl<'a> Scan<'a> {
    fn known(&mut self, p: &'a [u8]) -> bool {
        if p == self.last || p == b"xml" || p == b"xmlns" {
            return true;
        }
        if self.root.contains(&p) {
            self.last = p;
            return true;
        }
        self.inner.iter().any(|(_, q)| *q == p)
    }

    fn missing(&mut self, p: &'a [u8], name: bool) {
        if !self.all.contains(&p) {
            self.all.push(p);
        }
        if name && !self.names.contains(&p) {
            self.names.push(p);
        }
    }

    /// Reads the start tag at `i`, the byte after its `<`; the end is behind its `>`.
    fn open(&mut self, b: &'a [u8], mut i: usize) -> Option<usize> {
        let start = i;
        let mut colon = None;
        while is_name(b[i]) || b[i] == b':' {
            if b[i] == b':' {
                colon = Some(i);
            }
            i += 1;
            b.get(i)?;
        }
        let element = &b[start..i];
        // Declarations of the tag hold for its other names too, which wait for them.
        let mut wait: Vec<(&'a [u8], bool)> = Vec::new();
        if let Some(c) = colon {
            let p = &b[start..c];
            if !self.known(p) {
                wait.push((p, true));
            }
        }
        let end = loop {
            while is_space(*b.get(i)?) {
                i += 1;
            }
            match b[i] {
                b'>' => {
                    self.depth += 1;
                    break (i + 1, false);
                }
                b'/' if b.get(i + 1) == Some(&b'>') => break (i + 2, true),
                _ => {}
            }
            let from = i;
            let mut colon = None;
            while is_name(*b.get(i)?) || b[i] == b':' {
                if b[i] == b':' {
                    colon = Some(i);
                }
                i += 1;
            }
            let key = &b[from..i];
            while is_space(*b.get(i)?) {
                i += 1;
            }
            if key.is_empty() || b[i] != b'=' {
                return None;
            }
            i += 1;
            while is_space(*b.get(i)?) {
                i += 1;
            }
            let quote = b[i];
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            let value = i + 1;
            i = value + memchr::memchr(quote, &b[value..])?;
            let text = &b[value..i];
            i += 1;
            if let Some(c) = colon {
                let p = &b[from..c];
                if p == b"xmlns" {
                    let new = &b[c + 1..from + key.len()];
                    if self.root.len() + self.inner.len() > MAX_PREFIXES {
                        return None;
                    }
                    if self.depth == 0 {
                        self.root.push(new);
                    } else {
                        self.inner.push((self.depth, new));
                    }
                } else if !self.known(p) {
                    wait.push((p, true));
                }
            }
            if key.ends_with(b":Ignorable") || (key == b"Requires" && element.ends_with(b":Choice"))
            {
                let listed = text.split(|c| is_space(*c)).filter(|p| !p.is_empty());
                wait.extend(listed.map(|p| (p, false)));
            }
        };
        for (p, name) in wait {
            if !self.known(p) {
                self.missing(p, name);
            }
        }
        if end.1 {
            let depth = self.depth;
            self.close(depth);
        }
        (self.all.len() <= MAX_PREFIXES).then_some(end.0)
    }

    /// The declarations of an element at `depth` end with it.
    fn close(&mut self, depth: usize) {
        while self.inner.last().is_some_and(|(d, _)| *d >= depth) {
            self.inner.pop();
        }
    }
}

/// The prefixes that names, `Requires` and `Ignorable` of a part use where they are not
/// declared; `None` when it cannot be read. The second list has those of names only.
fn missing(xml: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    let mut s = Scan {
        root: Vec::new(),
        inner: Vec::new(),
        depth: 0,
        all: Vec::new(),
        names: Vec::new(),
        last: b"xml",
    };
    let mut at = 0;
    while let Some(i) = memchr::memchr(b'<', &xml[at..]).map(|i| at + i + 1) {
        let rest = &xml[i..];
        let skip = |start: &[u8], end: &[u8]| {
            rest.starts_with(start).then(|| {
                let end = memchr::memmem::find(&rest[start.len()..], end)? + end.len();
                Some(i + start.len() + end)
            })
        };
        at = match rest.first()? {
            b'/' => {
                s.depth = s.depth.checked_sub(1)?;
                let depth = s.depth;
                s.close(depth);
                i + memchr::memchr(b'>', rest)? + 1
            }
            b'?' => skip(b"?", b"?>")??,
            b'!' => skip(b"!--", b"-->").or_else(|| skip(b"![CDATA[", b"]]>"))??,
            _ => s.open(xml, i)?,
        };
    }
    let text = |l: Vec<&[u8]>| {
        l.into_iter()
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect()
    };
    (s.depth == 0).then(|| (text(s.all), text(s.names)))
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
            let k = a.key.as_ref();
            if k == key {
                ns = Some(a.value.into_owned());
            } else if k.ends_with(":Ignorable") {
                ignored = a.value.split_whitespace().any(|p| p == prefix);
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

/// A part as it is written: every prefix declared ([`declared`]) and every choice with what it
/// requires ([`required`]).
#[must_use]
pub fn complete<'a>(
    data: &'a [u8],
    bound: &dyn Fn(&str) -> Option<(String, bool)>,
) -> Cow<'a, [u8]> {
    let part = required(data).map_or(Cow::Borrowed(data), Cow::Owned);
    let part = match unsplit(&part) {
        Some(fixed) => Cow::Owned(fixed),
        None => part,
    };
    match part {
        Cow::Borrowed(data) => declared(data, bound),
        Cow::Owned(fixed) => Cow::Owned(declared(&fixed, bound).into_owned()),
    }
}

/// The chart part without `<c:splitType val="auto"/>`, which is the default (ECMA-376 Part 1,
/// §21.2.2.126 ofPieChart) but makes PowerPoint refuse the presentation as corrupt (observed). BlueOffice wrote
/// it so into pies of pies and bars of pies; `None` when it is not there.
fn unsplit(data: &[u8]) -> Option<Vec<u8>> {
    const AUTO: &[u8] = br#"<c:splitType val="auto"/>"#;
    let i = memchr::memmem::find(data, AUTO)?;
    let rest = &data[i + AUTO.len()..];
    let rest = unsplit(rest).unwrap_or_else(|| rest.to_vec());
    Some([&data[..i], &rest].concat())
}

/// The part with the attribute `Requires` on every `mc:Choice` (ECMA-376 Part 3, §10.2.2: it is
/// not optional); `None` when none lacks it. Excel writes the `c14:style` choice of a combined
/// chart as `<mc:Choice c14="c14">`: Excel opens that again, PowerPoint refuses a presentation
/// with such a chart as corrupt (observed). Only that form is mended: no `Requires`, and exactly one
/// attribute whose name is its value and a declared prefix.
fn required(data: &[u8]) -> Option<Vec<u8>> {
    const NAME: &[u8] = b"<mc:Choice";
    let mut out: Vec<u8> = Vec::new();
    let (mut done, mut from) = (0, 0);
    while let Some(i) = memchr::memmem::find(&data[from..], NAME).map(|i| from + i) {
        from = i + NAME.len();
        if !data.get(from).is_some_and(|c| is_space(*c)) {
            continue;
        }
        let mut at = from;
        let (mut misnamed, mut requires) = (Vec::new(), false);
        loop {
            at += data[at..].iter().position(|&c| !is_space(c))?;
            let len = data[at..].iter().position(|&c| !is_name(c) && c != b':')?;
            if len == 0 {
                break;
            }
            let key = &data[at..at + len];
            let eq = at + len + data[at + len..].iter().position(|&c| !is_space(c))?;
            if data[eq] != b'=' {
                break;
            }
            let open = eq + 1 + data[eq + 1..].iter().position(|&c| !is_space(c))?;
            if !matches!(data[open], b'"' | b'\'') {
                break;
            }
            let end = open + 1 + memchr::memchr(data[open], &data[open + 1..])?;
            requires |= key == b"Requires";
            if key == &data[open + 1..end] {
                misnamed.push((at, at + len));
            }
            at = end + 1;
        }
        let [(a, b)] = misnamed[..] else { continue };
        // The prefix is one declared on the choice, as Excel does, or on the root.
        let declares = |tag: &[u8]| {
            let key = [b"xmlns:", &data[a..b], b"="].concat();
            memchr::memmem::find_iter(tag, &key).any(|i| i > 0 && is_space(tag[i - 1]))
        };
        let root = (std::str::from_utf8(data).ok())
            .and_then(root_tag)
            .map_or(&b""[..], |(a, b)| &data[a..b]);
        if !requires && (declares(&data[from..at]) || declares(root)) {
            out.extend_from_slice(&data[done..a]);
            out.extend_from_slice(b"Requires");
            done = b;
        }
    }
    (done > 0).then(|| {
        out.extend_from_slice(&data[done..]);
        out
    })
}

/// Declares on the root of a part every prefix that is used where it is not declared: with the
/// namespace other parts of the file give it (`bound`), or else the usual one. Those of extensions
/// are listed in `mc:Ignorable`, but not when the file means another namespace than the usual one
/// and does not ignore it itself. A prefix nobody knows gets a namespace of its own, which readers
/// ignore. Other data than XML in UTF-8, and parts without a fault, stay as they are.
fn declared<'a>(data: &'a [u8], bound: &dyn Fn(&str) -> Option<(String, bool)>) -> Cow<'a, [u8]> {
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
        let _ = write!(tag, " xmlns:{p}=\"{ns}\"");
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
        let _ = write!(tag, " xmlns:mc=\"{MC}\"");
    }
    let _ = write!(tag, " mc:Ignorable=\"{}\"", prefixes.join(" "));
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

    // The choice of a combined chart as Excel saves it.
    #[test]
    fn a_choice_gets_its_requires() {
        let style = |attr: &str| {
            format!(
                r#"<c:s xmlns:c="u" xmlns:mc="m"><mc:Choice {attr} xmlns:c14="v"><c14:style val="102"/></mc:Choice></c:s>"#
            )
        };
        let good = style(r#"Requires="c14""#);
        assert_eq!(done(&style(r#"c14="c14""#)), good);
        assert_eq!(done(&style("c14 = 'c14'")), style("Requires = 'c14'"));
        // With `Requires`, without a declared prefix or with two it stays.
        for attr in [
            r#"a="b""#,
            r#"a="a""#,
            r#"c14="c14" c="c""#,
            r#"c14="c14" Requires="c14""#,
            r#"Requires="c14" c14="c14""#,
            "",
        ] {
            let xml = style(attr);
            assert_eq!(done(&xml), xml);
        }
        assert_eq!(done(&good), good);
        // Text and cut parts are not touched.
        for xml in [
            "<a xmlns='u'>x:Choice c14=c14</a>",
            "<mc:Choice c14=\"c14",
            "<mc:Choice ",
        ] {
            assert_eq!(required(xml.as_bytes()), None);
        }
    }

    #[test]
    fn the_default_split_of_a_pie_is_left_out() {
        let pie = |split: &str| format!(r#"<c:p xmlns:c="u"><c:g/>{split}<c:h/></c:p>"#);
        assert_eq!(done(&pie(r#"<c:splitType val="auto"/>"#)), pie(""));
        let own = pie(r#"<c:splitType val="pos"/>"#);
        assert_eq!(done(&own), own);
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
        let out = done("<a><own:b/></a>");
        assert!(out.contains(r#"mc:Ignorable="own""#), "{out}");
    }

    #[test]
    fn a_declaration_holds_for_its_element_only() {
        let of = |xml: &str| undeclared(xml.as_bytes());
        assert_eq!(
            of("<a><b xmlns:p='1' p:x='2'><p:c/><p:d></p:d></b><e/></a>"),
            [""; 0]
        );
        assert_eq!(of("<a><b xmlns:p='1'><p:c/></b><p:d/></a>"), ["p"]);
        assert_eq!(of("<a><b xmlns:p='1'/><p:d/></a>"), ["p"]);
        assert_eq!(
            of("<a><b p:x = '1' xmlns:p = '1'/><!-- <q:b> --><![CDATA[<q:c/>]]></a>"),
            [""; 0]
        );
        assert_eq!(
            of("<a><b><p:c xmlns:p='1'/></b><b><q:c x='a > b'/></b></a>"),
            ["q"]
        );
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
