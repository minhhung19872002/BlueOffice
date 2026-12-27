//! Equations in the web pages of word processors: Office Math (ECMA-376 Part 1, §22.1) as
//! elements of the page, for programs that know it inside a conditional comment.
//!
//! ```html
//! <!--[if gte msEquation 12]><m:oMath>…</m:oMath><![endif]--><![if !msEquation]>text<![endif]>
//! ```
//!
//! In a page the text of a run stands in the run itself, and its style is that of the elements
//! around it.

use crate::entities;

/// Element names of §22.1: a page may have them in any case.
const NAMES: &[&str] = &[
    "acc",
    "accPr",
    "aln",
    "alnScr",
    "argPr",
    "argSz",
    "bar",
    "barPr",
    "baseJc",
    "begChr",
    "borderBox",
    "borderBoxPr",
    "box",
    "boxPr",
    "brk",
    "cGp",
    "cGpRule",
    "chr",
    "count",
    "cSp",
    "ctrlPr",
    "d",
    "deg",
    "degHide",
    "den",
    "diff",
    "dPr",
    "e",
    "endChr",
    "eqArr",
    "eqArrPr",
    "f",
    "fName",
    "fPr",
    "func",
    "funcPr",
    "groupChr",
    "groupChrPr",
    "grow",
    "hideBot",
    "hideLeft",
    "hideRight",
    "hideTop",
    "jc",
    "lim",
    "limLoc",
    "limLow",
    "limLowPr",
    "limUpp",
    "limUppPr",
    "lit",
    "m",
    "maxDist",
    "mc",
    "mcJc",
    "mcPr",
    "mcs",
    "mPr",
    "mr",
    "nary",
    "naryPr",
    "noBreak",
    "nor",
    "num",
    "objDist",
    "oMath",
    "oMathPara",
    "oMathParaPr",
    "opEmu",
    "phant",
    "phantPr",
    "plcHide",
    "pos",
    "r",
    "rad",
    "radPr",
    "rPr",
    "rSp",
    "rSpRule",
    "scr",
    "sepChr",
    "show",
    "shp",
    "sPre",
    "sPrePr",
    "sSub",
    "sSubPr",
    "sSubSup",
    "sSubSupPr",
    "sSup",
    "sSupPr",
    "strikeBLTR",
    "strikeH",
    "strikeTLBR",
    "strikeV",
    "sty",
    "sub",
    "subHide",
    "sup",
    "supHide",
    "t",
    "transp",
    "type",
    "vertJc",
    "zeroAsc",
    "zeroDesc",
    "zeroWid",
];

/// Deepest nesting of an equation that is read.
const MAX_DEPTH: usize = 200;

enum Token<'a> {
    Text(&'a str),
    /// Name, attributes, `true` when it has no content.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
}

/// Tags and text of `src`; comments and declarations are left out.
fn tokens(src: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find('<') {
        if i > 0 {
            out.push(Token::Text(&rest[..i]));
        }
        let tag = &rest[i..];
        // `>` in a quoted value does not end a tag.
        let mut quote = None;
        let end = tag.char_indices().find_map(|(at, c)| match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
                None
            }
            None if c == '>' => Some(at),
            None => {
                quote = (c == '"' || c == '\'').then_some(c);
                None
            }
        });
        let Some(end) = end else { return out };
        rest = &tag[end + 1..];
        let inner = &tag[1..end];
        if let Some(name) = inner.strip_prefix('/') {
            out.push(Token::Close(name.trim()));
        } else if !inner.starts_with(['!', '?']) {
            let (inner, empty) = match inner.strip_suffix('/') {
                Some(x) => (x, true),
                None => (inner, false),
            };
            let at = (inner.find(char::is_whitespace)).unwrap_or(inner.len());
            out.push(Token::Open(&inner[..at], &inner[at..], empty));
        }
    }
    if !rest.is_empty() {
        out.push(Token::Text(rest));
    }
    out
}

/// The value of the attribute with local name `val`, decoded.
fn val(attrs: &str) -> Option<String> {
    let mut from = 0;
    loop {
        let i = from + attrs.get(from..)?.find("val")?;
        from = i + 3;
        let before = attrs[..i].chars().next_back();
        if !before.is_none_or(|c| c == ':' || c.is_whitespace()) {
            continue;
        }
        let Some(v) = attrs[from..].trim_start().strip_prefix('=') else {
            continue;
        };
        let v = v.trim_start();
        let q = v.chars().next()?;
        let v = if matches!(q, '"' | '\'') {
            v[1..].split(q).next()?
        } else {
            v.split(char::is_whitespace).next()?
        };
        return Some(entities::decode(v));
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A run being read.
#[derive(Default)]
struct Run {
    /// Its properties: name and element.
    props: Vec<(&'static str, String)>,
    text: String,
    bold: bool,
    italic: bool,
}

impl Run {
    fn write(mut self, out: &mut String) {
        if self.text.is_empty() {
            return;
        }
        // §22.1.2.111 sty: italic when nothing says otherwise.
        let said = (self.props.iter()).any(|(n, _)| matches!(*n, "sty" | "nor"));
        let style = match (self.bold, self.italic) {
            (false, true) => None,
            (false, false) => Some("p"),
            (true, false) => Some("b"),
            (true, true) => Some("bi"),
        };
        if let Some(s) = style.filter(|_| !said) {
            let at = (self.props.iter())
                .take_while(|(n, _)| matches!(*n, "lit" | "scr"))
                .count();
            (self.props).insert(at, ("sty", format!("<m:sty m:val=\"{s}\"/>")));
        }
        out.push_str("<m:r>");
        if !self.props.is_empty() {
            out.push_str("<m:rPr>");
            self.props.iter().for_each(|(_, x)| out.push_str(x));
            out.push_str("</m:rPr>");
        }
        out.push_str("<m:t xml:space=\"preserve\">");
        out.push_str(&esc(&self.text));
        out.push_str("</m:t></m:r>");
    }
}

fn known(name: &str) -> Option<&'static str> {
    let (prefix, local) = name.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("m") {
        return None;
    }
    (NAMES.iter().copied()).find(|n| n.eq_ignore_ascii_case(local))
}

/// The equation in `page`, the content of a conditional comment, as Office Math Markup.
pub(crate) fn from_page(page: &str) -> Option<String> {
    let mut xml = String::new();
    let mut open: Vec<&'static str> = Vec::new();
    let mut run: Option<Run> = None;
    let mut align = None;
    let (mut bold, mut italic) = (0u32, 0u32);
    for t in tokens(page) {
        match t {
            Token::Text(t) => {
                if let Some(r) = run
                    .as_mut()
                    .filter(|_| matches!(open.last(), Some(&("r" | "t"))))
                {
                    // Lines are broken anywhere.
                    let t = entities::decode(t);
                    for c in t.chars() {
                        let space = matches!(c, ' ' | '\n' | '\r' | '\t');
                        if !space {
                            r.text.push(c);
                        } else if !r.text.ends_with(' ') {
                            r.text.push(' ');
                        }
                    }
                }
            }
            Token::Open(name, attrs, empty) => {
                let Some(n) = known(name) else {
                    match name.to_ascii_lowercase().as_str() {
                        "b" | "strong" => bold += 1,
                        "i" | "em" => italic += 1,
                        _ => {}
                    }
                    continue;
                };
                let v = val(attrs).map_or(String::new(), |v| format!(" m:val=\"{}\"", esc(&v)));
                if n == "jc" {
                    align = align.or_else(|| val(attrs));
                }
                if let Some(r) = &mut run {
                    if open.last() == Some(&"rPr") {
                        r.props.push((n, format!("<m:{n}{v}/>")));
                    }
                } else if n == "r" {
                    run = Some(Run {
                        bold: bold > 0,
                        italic: italic > 0,
                        ..Run::default()
                    });
                } else {
                    xml.push_str(&format!("<m:{n}{v}{}>", if empty { "/" } else { "" }));
                }
                if !empty {
                    if open.len() >= MAX_DEPTH {
                        return None;
                    }
                    open.push(n);
                } else if n == "r" {
                    run = None;
                }
            }
            Token::Close(name) => {
                let Some(n) = known(name) else {
                    match name.to_ascii_lowercase().as_str() {
                        "b" | "strong" => bold = bold.saturating_sub(1),
                        "i" | "em" => italic = italic.saturating_sub(1),
                        _ => {}
                    }
                    continue;
                };
                if open.pop() != Some(n) {
                    return None;
                }
                if n == "r" {
                    if let Some(r) = run.take() {
                        r.write(&mut xml);
                    }
                } else if run.is_none() {
                    xml.push_str(&format!("</m:{n}>"));
                }
            }
        }
    }
    if !open.is_empty() || !(xml.starts_with("<m:oMath>") || xml.starts_with("<m:oMathPara>")) {
        return None;
    }
    // Read and written again: only what an equation can hold, where it can hold it.
    let nodes = bo_math::from_omml(&xml).filter(|n| !n.is_empty())?;
    let math = bo_math::to_omml(&nodes);
    if xml.starts_with("<m:oMath>") {
        return Some(math);
    }
    // §22.1.2.51 jc of a display equation.
    let props = (align.as_deref())
        .filter(|a| matches!(*a, "left" | "right" | "center" | "centerGroup"))
        .map(|a| format!("<m:oMathParaPr><m:jc m:val=\"{a}\"/></m:oMathParaPr>"))
        .unwrap_or_default();
    Some(format!("<m:oMathPara>{props}{math}</m:oMathPara>"))
}

/// The equation `xml` (`m:oMath` or `m:oMathPara`) for a page; `text` is shown where equations
/// are not known. The page must declare the prefix ([`NS`]) in its `html` element.
#[must_use]
pub fn to_page(xml: &str, text: &str) -> String {
    let mut out = String::from("<!--[if gte msEquation 12]>");
    let all = tokens(xml);
    let prefix = all.iter().find_map(|t| match t {
        Token::Open(n, ..) => Some(n.split_once(':').map_or("", |(p, _)| p)),
        _ => None,
    });
    let local = |n: &str| -> Option<&'static str> {
        let l = match n.split_once(':') {
            Some((p, l)) => (Some(p) == prefix).then_some(l)?,
            None => prefix.is_none_or(str::is_empty).then_some(n)?,
        };
        NAMES.iter().copied().find(|x| *x == l)
    };
    // Styles of the runs: the elements around them.
    let mut around: Vec<&str> = Vec::new();
    let mut in_text = false;
    for (i, t) in all.iter().enumerate() {
        match t {
            Token::Text(t) => {
                if in_text {
                    out.push_str(t);
                }
            }
            Token::Open(n, attrs, empty) => match local(n) {
                Some("t") => in_text = !empty,
                Some("r") => {
                    let props = all[i + 1..]
                        .iter()
                        .take_while(|t| !matches!(t, Token::Close(c) if local(c) == Some("r")));
                    let mut style = "i";
                    for p in props {
                        if let Token::Open(n, a, _) = p {
                            match local(n) {
                                Some("nor") => style = "",
                                Some("sty") => {
                                    style = match val(a).as_deref() {
                                        Some("p") => "",
                                        Some("b") => "b",
                                        Some("bi") => "bi",
                                        _ => "i",
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    if !empty {
                        style.chars().for_each(|c| out.push_str(&format!("<{c}>")));
                        around.push(style);
                        out.push_str("<m:r>");
                    }
                }
                Some(n) => {
                    let v = val(attrs).map_or(String::new(), |v| format!(" m:val=\"{}\"", esc(&v)));
                    out.push_str(&format!("<m:{n}{v}{}>", if *empty { "/" } else { "" }));
                }
                None => {}
            },
            Token::Close(n) => match local(n) {
                Some("t") => in_text = false,
                Some(n) => {
                    out.push_str(&format!("</m:{n}>"));
                    if n == "r" {
                        let style = around.pop().unwrap_or_default();
                        (style.chars().rev()).for_each(|c| out.push_str(&format!("</{c}>")));
                    }
                }
                None => {}
            },
        }
    }
    // Text cannot end the comment it stands in.
    let out = out
        .replace("--", "&#45;&#45;")
        .replacen("<!&#45;&#45;", "<!--", 1);
    format!(
        "{out}<![endif]--><![if !msEquation]>{}<![endif]>",
        esc(text)
    )
}

/// Attributes of the `html` element of a page with equations.
pub const NS: &str = "xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:w=\"urn:schemas-microsoft-com:office:word\" xmlns:m=\"http://schemas.microsoft.com/office/2004/12/omml\"";

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const XML: &str = "<m:oMath><m:f><m:fPr><m:type m:val=\"lin\"/></m:fPr><m:num><m:r><m:t>a &lt; b--c</m:t></m:r></m:num><m:den><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>sin</m:t></m:r></m:den></m:f></m:oMath>";

    fn comment(page: &str) -> &str {
        let at = page.find("]>").unwrap() + 2;
        &page[at..page.find("<![endif]-->").unwrap()]
    }

    #[test]
    fn an_equation_goes_to_a_page_and_back() {
        let page = to_page(XML, "a/b");
        assert!(page.contains("<i><m:r>a &lt; b"), "{page}");
        assert!(page.contains("</m:rPr>sin</m:r>"), "{page}");
        assert!(page.ends_with("<![if !msEquation]>a/b<![endif]>"));
        assert_eq!(page.matches("-->").count(), 1);
        let back = from_page(comment(&page)).unwrap();
        assert!(bo_math::read::same_omml(&back, XML), "{back}");
        // Any prefix, text of other elements left out.
        let other = "<x:oMath xmlns:x=\"u\" xmlns:w=\"v\"><x:r><w:rPr><w:b/></w:rPr><x:t>k</x:t></x:r></x:oMath>";
        assert!(to_page(other, "").contains("<m:oMath><i><m:r>k</m:r></i></m:oMath>"));
    }

    #[test]
    fn a_page_of_a_word_processor() {
        let page = "<m:oMathPara><m:oMathParaPr><m:jc m:val=\"left\"/></m:oMathParaPr><m:oMath><m:sSup><m:sSupPr><span\n style='font-family:\"Cambria Math\",serif'><m:ctrlPr></m:ctrlPr></span></m:sSupPr><m:e><i\n style='x'><span lang=VI><m:r>ax</m:r></span></i></m:e><m:sup><i><m:r>2</m:r></i></m:sup></m:sSup><b><m:r>+\n1</m:r></b></m:oMath></m:oMathPara>";
        let xml = from_page(page).unwrap();
        assert!(xml.starts_with(
            "<m:oMathPara><m:oMathParaPr><m:jc m:val=\"left\"/></m:oMathParaPr><m:oMath><m:sSup>"
        ));
        let nodes = bo_math::from_omml(&xml).unwrap();
        assert_eq!(bo_math::to_linear(&nodes).replace(' ', ""), "〖ax〗^2+1");
        assert!(xml.contains("m:val=\"b\""), "{xml}");
    }

    #[test]
    fn what_is_no_equation() {
        for s in [
            "",
            "text",
            "<m:r>a</m:r>",
            "<m:oMath>",
            "<m:oMath></m:f></m:oMath>",
            "<m:oMath></m:oMath>",
            "<m:oMath><m:r>a",
            "<m:oMath x=\"",
        ] {
            assert_eq!(from_page(s), None, "{s}");
        }
        assert_eq!(from_page(&"<m:oMath>".repeat(5000)), None);
        let odd = from_page("<m:oMath><script>x</script><w:p/><m:r>a</m:r></m:oMath>").unwrap();
        assert!(!odd.contains("w:p") && !odd.contains("script"), "{odd}");
    }
}
