//! What an index keeps besides words (round 29): custom properties of the document (ISO 32000-1
//! §14.3.3), fields of its XMP metadata (§14.3.2) and the text under structure tags (§14.7),
//! each only when the index was told to; and the queries that ask for them: `Name=value`,
//! for numbers and dates also `Name<value` and `Name>value`.
use bo_pdfread::PdfDocument;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Longest text kept of one value.
const LONG: usize = 2000;

/// Kind of a custom property, in the order the dialog lists them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Kind29 {
    #[default]
    Text,
    Number,
    Date,
}

impl Kind29 {
    pub(crate) const ALL: [Self; 3] = [Self::Text, Self::Number, Self::Date];

    pub(crate) fn at(k: usize) -> Self {
        Self::ALL.get(k).copied().unwrap_or_default()
    }

    pub(crate) fn place(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// What to keep.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Wanted29 {
    pub props: Vec<(String, Kind29)>,
    pub xmp: Vec<String>,
    pub tags: Vec<String>,
}

/// A value found in file `file`; `page` from 0 (0 for what belongs to the whole document).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fact29 {
    pub file: u32,
    pub page: u32,
    pub name: String,
    pub text: String,
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// White space as single spaces, cut to a sensible length.
fn plain(s: &str) -> String {
    let mut t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((k, _)) = t.char_indices().nth(LONG) {
        t.truncate(k);
    }
    t
}

impl Wanted29 {
    /// The wanted values of a document.
    pub(crate) fn read(&self, doc: &mut PdfDocument, file: u32) -> Vec<Fact29> {
        let mut out = Vec::new();
        let mut put = |page: usize, name: &str, text: &str| {
            let text = plain(text);
            if !text.is_empty() {
                let (page, name) = (u32::try_from(page).unwrap_or(0), name.to_owned());
                out.push(Fact29 {
                    file,
                    page,
                    name,
                    text,
                });
            }
        };
        if !self.props.is_empty() {
            for (name, value) in doc.custom_info() {
                if let Some((n, _)) = self.props.iter().find(|p| same(&p.0, &name)) {
                    put(0, n, &value);
                }
            }
        }
        if !self.xmp.is_empty() {
            let packet = doc.xmp_text().unwrap_or_default();
            for n in &self.xmp {
                for v in xmp_values(&packet, n) {
                    put(0, n, &v);
                }
            }
        }
        if !self.tags.is_empty() {
            for (page, n, text) in self.tagged(doc) {
                put(page, &n, &text);
            }
        }
        out
    }

    /// Text under the wanted tags: page, tag and text.
    fn tagged(&self, doc: &mut PdfDocument) -> Vec<(usize, String, String)> {
        let nodes = doc.structure();
        // The wanted element each one belongs to.
        let mut owner: Vec<Option<(usize, usize)>> = Vec::with_capacity(nodes.len());
        for (i, n) in nodes.iter().enumerate() {
            let own = self.tags.iter().position(|t| same(t, &n.kind));
            let up = n.parent.and_then(|p| owner.get(p).copied().flatten());
            owner.push(own.map(|t| (i, t)).or(up));
        }
        let mut texts: HashMap<usize, HashMap<i64, String>> = HashMap::new();
        let mut found: BTreeMap<(usize, usize), (usize, String)> = BTreeMap::new();
        for (n, o) in nodes.iter().zip(&owner) {
            let Some(o) = o else { continue };
            for (page, id) in &n.content {
                let on = texts
                    .entry(*page)
                    .or_insert_with(|| doc.tagged_text(*page).map(|t| t.0).unwrap_or_default());
                if let Some(t) = on.get(id) {
                    let e = found.entry(*o).or_insert((*page, String::new()));
                    e.1.push(' ');
                    e.1.push_str(t);
                }
            }
        }
        found
            .into_iter()
            .map(|((_, t), (page, text))| (page, self.tags[t].clone(), text))
            .collect()
    }

    /// The query when it asks for one of the kept values.
    pub(crate) fn query(&self, q: &str) -> Option<Query29> {
        let at = q.find(['=', '<', '>'])?;
        let name = q[..at].trim().trim_matches('"');
        let value = q[at + 1..].trim().trim_matches('"').to_owned();
        let op = q[at..].chars().next()?;
        let prop = self.props.iter().find(|p| same(&p.0, name));
        let known = prop.is_some() || self.xmp.iter().chain(&self.tags).any(|n| same(n, name));
        let kind = prop.map_or(Kind29::Text, |p| p.1);
        // Text is not ordered; what looks like it is a plain search.
        if !known || value.is_empty() || (kind == Kind29::Text && op != '=') {
            return None;
        }
        Some(Query29 {
            name: name.to_owned(),
            op,
            value,
            kind,
        })
    }

    /// Names as one text: an index made for others is read again.
    pub(crate) fn mark(&self) -> String {
        let props = self.props.iter().map(|p| p.0.as_str());
        let lists: [BTreeSet<&str>; 3] = [
            props.collect(),
            self.xmp.iter().map(String::as_str).collect(),
            self.tags.iter().map(String::as_str).collect(),
        ];
        lists
            .map(|l| l.into_iter().collect::<Vec<_>>().join("\u{1}"))
            .join("\u{2}")
    }
}

/// A question about a kept value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Query29 {
    name: String,
    op: char,
    pub value: String,
    kind: Kind29,
}

impl Query29 {
    pub(crate) fn hits(&self, f: &Fact29) -> bool {
        use std::cmp::Ordering::{Equal, Greater, Less};
        if !same(&f.name, &self.name) {
            return false;
        }
        let order = match self.kind {
            Kind29::Text => {
                return f.text.to_lowercase().contains(&self.value.to_lowercase());
            }
            Kind29::Number => {
                let n = |s: &str| s.trim().replace(',', "").parse::<i64>().ok();
                n(&f.text).zip(n(&self.value)).map(|(a, b)| a.cmp(&b))
            }
            Kind29::Date => day(&f.text).zip(day(&self.value)).map(|(a, b)| a.cmp(&b)),
        };
        match self.op {
            '<' => order == Some(Less),
            '>' => order == Some(Greater),
            _ => order == Some(Equal),
        }
    }
}

/// Year, month and day of `D:20261225…`, `2026-12-25…` or `25/12/2026`.
fn day(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches("D:");
    let parts: Vec<&str> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .collect();
    let n = |t: &str| t.parse::<u32>().ok();
    let whole = parts.first()?;
    let d = if whole.len() >= 8 {
        (
            n(whole.get(..4)?)?,
            n(whole.get(4..6)?)?,
            n(whole.get(6..8)?)?,
        )
    } else {
        let (a, b, c) = (n(whole)?, n(parts.get(1)?)?, n(parts.get(2)?)?);
        if whole.len() == 4 {
            (a, b, c)
        } else {
            (c, b, a)
        }
    };
    ((1..=12).contains(&d.1) && (1..=31).contains(&d.2)).then_some(d)
}

/// Values of XMP field `name` (`dc:title`, or only `title`): elements and attributes.
fn xmp_values(packet: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let fits = |n: &str| same(n, name) || n.split_once(':').is_some_and(|(_, l)| same(l, name));
    let mut at = 0;
    while let Some(k) = packet[at..].find('<') {
        let start = at + k + 1;
        let Some(end) = packet[start..].find('>').map(|e| start + e) else {
            break;
        };
        at = end + 1;
        let tag = &packet[start..end];
        if tag.starts_with(['/', '?', '!']) {
            continue;
        }
        let stop = tag
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let (element, rest) = tag.split_at(stop);
        // Attributes: `ns:name="value"`.
        let mut rest = rest;
        while let Some((n, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
                break;
            };
            let Some((value, more)) = after[1..].split_once(quote) else {
                break;
            };
            if fits(n.trim()) {
                out.push(unescape(value));
            }
            rest = more;
        }
        if fits(element) && !tag.ends_with('/') {
            if let Some(close) = packet[at..].find(&format!("</{element}")) {
                out.push(unescape(&text_of(&packet[at..at + close])));
            }
        }
    }
    out
}

/// Text between the tags of `s`.
fn text_of(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => {
                inside = true;
                out.push(' ');
            }
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn unescape(s: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(s.to_owned(), |s, (a, b)| s.replace(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xmp_fields_are_read_from_elements_and_attributes() {
        let x = "<?xpacket?><rdf:RDF><rdf:Description xmp:Rating=\"5\" pdf:Kind='a &amp; b'>\
            <dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Ngày &lt;1&gt;</rdf:li></rdf:Alt>\
            </dc:title><dc:empty/></rdf:Description></rdf:RDF>";
        let one = |n: &str| {
            xmp_values(x, n)
                .iter()
                .map(|v| plain(v))
                .collect::<Vec<_>>()
        };
        assert_eq!(one("dc:title"), ["Ngày <1>"]);
        assert_eq!(one("Title"), ["Ngày <1>"]);
        assert_eq!(one("rating"), ["5"]);
        assert_eq!(one("pdf:Kind"), ["a & b"]);
        assert_eq!(one("empty").len(), 0);
        assert_eq!(xmp_values("<a b=<c", "b").len(), 0);
    }

    #[test]
    fn values_compare_by_their_kind() {
        let w = Wanted29 {
            props: vec![
                ("Client".into(), Kind29::Text),
                ("Amount".into(), Kind29::Number),
                ("Due".into(), Kind29::Date),
            ],
            xmp: vec!["dc:title".into()],
            tags: vec!["H1".into()],
        };
        let hit = |q: &str, name: &str, text: &str| {
            let f = Fact29 {
                file: 0,
                page: 0,
                name: name.into(),
                text: text.into(),
            };
            w.query(q).expect("a question").hits(&f)
        };
        assert!(hit("client = blue", "Client", "Bluestar"));
        assert!(!hit("client=blue", "Amount", "Bluestar"));
        assert!(hit("Amount > 900", "Amount", "1,000"));
        assert!(!hit("Amount<900", "Amount", "1000"));
        assert!(hit("Due=2026-12-25", "Due", "D:20261225100000+07'00'"));
        assert!(hit("Due < 26/12/2026", "Due", "2026-12-25"));
        assert!(hit("h1=\"intro\"", "H1", "1. Introduction"));
        assert_eq!(w.query("Client > a"), None, "text has no order");
        assert_eq!(w.query("other=1"), None);
        assert_eq!(w.query("a b"), None);
    }
}
