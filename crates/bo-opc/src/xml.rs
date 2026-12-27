//! Small helpers around `quick-xml` shared by the format crates.
//!
//! All readers built from here enforce a maximum element depth to protect
//! against maliciously nested documents (prompt §5.9).

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Maximum element nesting accepted when parsing untrusted XML.
pub const MAX_DEPTH: usize = 256;

/// Whether XML 1.0 (§2.2 Char) allows `c`: a control character makes a part unreadable, also
/// as a character reference.
#[must_use]
pub fn is_xml_char(c: char) -> bool {
    !matches!(c, '\0'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}')
}

/// Escape text for XML element content / attribute values; characters XML has no form for go.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ if !is_xml_char(c) => {}
            _ => out.push(c),
        }
    }
    out
}

/// Whether `xml` is one whole element with every tag closed and no attribute twice.
#[must_use]
pub fn well_formed(xml: &str) -> bool {
    let mut r = Reader::from_str(xml);
    let (mut depth, mut roots) = (0usize, 0usize);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                roots += usize::from(depth == 0);
                depth += 1;
                if depth > MAX_DEPTH || e.attributes().any(|a| a.is_err()) {
                    return false;
                }
            }
            Ok(Event::Empty(e)) => {
                roots += usize::from(depth == 0);
                if e.attributes().any(|a| a.is_err()) {
                    return false;
                }
            }
            Ok(Event::End(_)) => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            Ok(Event::Eof) => return depth == 0 && roots == 1,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

/// Return the (unescaped) value of attribute `local_name` (prefix ignored).
pub fn attr(e: &BytesStart<'_>, local_name: &[u8]) -> Option<String> {
    for a in e.attributes().flatten() {
        if a.key.local_name().as_ref().as_bytes() == local_name {
            return Some(unescape(&a.value));
        }
    }
    None
}

/// Unescape the five predefined entities and numeric character references.
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(end) = tail.find(';') {
            let ent = &tail[1..end];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(c) = rep {
                out.push(c);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// A depth-limited pull reader over an in-memory XML buffer.
pub struct XmlReader<'a> {
    inner: Reader<&'a [u8]>,
    data: &'a [u8],
    depth: usize,
    part: String,
    /// Bytes passed over by [`XmlReader::advance`], unknown to `inner`.
    advanced: usize,
    /// The last event read was a tag (`inner` then stands right behind it).
    after_tag: bool,
}

impl<'a> XmlReader<'a> {
    /// Create a reader. `part` is used in error messages.
    pub fn new(data: &'a [u8], part: &str) -> Self {
        let mut inner = Reader::from_reader(data);
        inner.config_mut().trim_text(false);
        XmlReader {
            inner,
            data,
            depth: 0,
            part: part.to_owned(),
            advanced: 0,
            after_tag: false,
        }
    }

    /// [`XmlReader::new`] for a piece of a part found `depth` elements deep: the nesting
    /// limit counts from there.
    pub fn at_depth(data: &'a [u8], part: &str, depth: usize) -> Self {
        XmlReader {
            depth,
            ..XmlReader::new(data, part)
        }
    }

    /// The input not read yet, for callers with a faster scanner for the most frequent
    /// elements. `None` unless the last event was a tag: only then nothing of the input is
    /// already taken in.
    pub fn rest(&self) -> Option<&'a [u8]> {
        self.after_tag.then(|| *self.inner.get_ref())
    }

    /// Passes over the first `n` bytes of [`XmlReader::rest`]: complete elements (and
    /// white space between them) the caller has read itself.
    pub fn advance(&mut self, n: usize) {
        if self.after_tag {
            let r = self.inner.get_mut();
            let n = n.min(r.len());
            *r = &r[n..];
            self.advanced += n;
        }
    }

    /// Byte offset just after the last event read.
    pub fn pos(&self) -> usize {
        usize::try_from(self.inner.buffer_position())
            .unwrap_or(usize::MAX)
            .saturating_add(self.advanced)
    }

    /// Source text between two offsets (lossy for invalid UTF-8).
    pub fn slice(&self, start: usize, end: usize) -> String {
        let end = end.min(self.data.len());
        let start = start.min(end);
        String::from_utf8_lossy(&self.data[start..end]).into_owned()
    }

    /// Current element depth (number of open elements).
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Read the next event; `Empty` elements are reported as-is (no matching End).
    pub fn read(&mut self) -> crate::Result<Event<'a>> {
        self.after_tag = false;
        let ev = self
            .inner
            .read_event()
            .map_err(|e| self.err(&e.to_string()))?;
        match &ev {
            Event::Start(_) => {
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(self.err("maximum XML nesting depth exceeded"));
                }
            }
            Event::End(_) => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        self.after_tag = matches!(ev, Event::Start(_) | Event::Empty(_) | Event::End(_));
        Ok(ev)
    }

    /// Skip the remainder of the element whose `Start` was just read.
    pub fn skip_element(&mut self) -> crate::Result<()> {
        let target = self.depth - 1;
        loop {
            match self.read()? {
                Event::End(_) if self.depth == target => return Ok(()),
                Event::Eof => return Err(self.err("unexpected end of document")),
                _ => {}
            }
        }
    }

    /// Build an XML error for this part.
    pub fn err(&self, message: &str) -> crate::OpcError {
        crate::OpcError::Xml {
            part: self.part.clone(),
            message: message.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_roundtrip() {
        let s = "a<b>&\"c'";
        assert_eq!(unescape(&escape(s)), s);
        assert_eq!(unescape("&#x1EA0;&#273;"), "Ạđ");
        assert_eq!(unescape("a & b"), "a & b");
        // XML 1.0, §2.2: no control characters but tab and line ends.
        assert_eq!(escape("a\u{1}\tb\n\u{FFFF}ệ"), "a\tb\nệ");
    }

    #[test]
    fn advance_passes_over_elements() {
        let xml = "<a><b>1</b> <b>2</b><c x=\"&lt;\">t</c></a>";
        let mut r = XmlReader::new(xml.as_bytes(), "/a.xml");
        assert!(r.rest().is_none());
        assert!(matches!(r.read().unwrap(), Event::Start(_)));
        let rest = r.rest().unwrap();
        assert!(rest.starts_with(b"<b>1</b> <b>"));
        r.advance("<b>1</b> <b>2</b>".len());
        let start = r.pos();
        let Event::Start(c) = r.read().unwrap() else {
            panic!("c expected");
        };
        assert_eq!(attr(&c, b"x").as_deref(), Some("<"));
        assert_eq!(r.depth(), 2);
        assert!(matches!(r.read().unwrap(), Event::Text(_)));
        assert!(r.rest().is_none(), "text read: the next tag is half way in");
        assert!(matches!(r.read().unwrap(), Event::End(_)));
        assert_eq!(r.slice(start, r.pos()), "<c x=\"&lt;\">t</c>");
        assert!(matches!(r.read().unwrap(), Event::End(_)));
        assert!(matches!(r.read().unwrap(), Event::Eof));
    }

    #[test]
    fn depth_limit() {
        let deep = "<a>".repeat(MAX_DEPTH + 1);
        let mut r = XmlReader::new(deep.as_bytes(), "/deep.xml");
        let mut failed = false;
        for _ in 0..=MAX_DEPTH + 1 {
            if r.read().is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed);
    }
}
