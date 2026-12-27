//! "HTML Format": a web page in UTF-8 behind a header with byte offsets.

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

/// `html` as clipboard data. A page that marks its fragment is taken as it is, anything else
/// becomes the fragment of a page.
#[must_use]
pub fn html_format(html: &str) -> String {
    let page = if html.contains(START) && html.contains(END) {
        html.to_owned()
    } else {
        format!("<html><body>\r\n{START}{html}{END}\r\n</body></html>")
    };
    let header = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let at = header(0, 0, 0, 0).len();
    let from = page.find(START).map_or(0, |i| i + START.len());
    let to = page.rfind(END).unwrap_or(page.len()).max(from);
    header(at, at + page.len(), at + from, at + to) + &page
}

/// The whole page of clipboard data in "HTML Format". The offsets of the header are not needed
/// for it, and not all programs count them right.
#[must_use]
pub fn html_page(data: &[u8]) -> Option<String> {
    let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
    let data = &data[..end];
    let at = data.iter().position(|b| *b == b'<')?;
    Some(String::from_utf8_lossy(&data[at..]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(s: &str, name: &str) -> usize {
        let at = s.find(name).expect("field") + name.len() + 1;
        s[at..at + 10].parse().expect("number")
    }

    #[test]
    fn offsets_count_bytes() {
        let s = html_format("<p>Tiếng Việt</p>");
        let part = |a: &str, b: &str| &s[field(&s, a)..field(&s, b)];
        assert_eq!(part("StartFragment", "EndFragment"), "<p>Tiếng Việt</p>");
        assert!(part("StartHTML", "EndHTML").starts_with("<html>"));
        assert_eq!(field(&s, "EndHTML"), s.len());
    }

    #[test]
    fn a_page_keeps_its_head() {
        let page = "<html xmlns:x=\"urn:x\"><head><style>td{}</style></head><body><!--StartFragment--><b>a</b><!--EndFragment--></body></html>";
        let s = html_format(page);
        assert_eq!(&s[field(&s, "StartHTML")..], page);
        assert_eq!(
            &s[field(&s, "StartFragment")..field(&s, "EndFragment")],
            "<b>a</b>"
        );
        assert_eq!(
            html_page(format!("{s}\0\0").as_bytes()).as_deref(),
            Some(page)
        );
    }

    #[test]
    fn data_of_other_programs() {
        assert_eq!(html_page(b""), None);
        assert_eq!(html_page(b"Version:0.9\r\nStartHTML:-1"), None);
        assert_eq!(
            html_page(b"StartHTML:99999\r\n<i>\xff</i>").as_deref(),
            Some("<i>\u{fffd}</i>")
        );
        // The marks the wrong way round.
        let s = html_format("<!--EndFragment-->a<!--StartFragment-->");
        assert!(field(&s, "StartFragment") <= field(&s, "EndFragment"));
    }
}
