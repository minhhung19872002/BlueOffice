//! Edits of one object of a sheet's drawing as XML (ECMA-376 Part 1, §20.5.2.29 `xdr:sp` and its
//! kin). An edit runs on the object as it is drawn and on the one in the file, whose prefixes
//! may differ and whose extensions stay: elements are found by their local names.

use bo_model::slide::{XmlElement, XmlNode};

/// Local part of a qualified name.
pub(super) fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// `name` in the namespace prefix of `like`.
fn named_as(like: &str, name: &str) -> String {
    like.rsplit_once(':')
        .map_or_else(|| name.to_owned(), |(p, _)| format!("{p}:{name}"))
}

pub(super) fn elements(el: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    el.children.iter().filter_map(|c| match c {
        XmlNode::Element(e) => Some(e),
        XmlNode::Text(_) => None,
    })
}

pub(super) fn find<'a>(el: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    elements(el).find(|e| local(&e.name) == name)
}

pub(super) fn find_mut<'a>(el: &'a mut XmlElement, name: &str) -> Option<&'a mut XmlElement> {
    el.children.iter_mut().find_map(|c| match c {
        XmlNode::Element(e) if local(&e.name) == name => Some(e),
        _ => None,
    })
}

pub(super) fn attr<'a>(el: &'a XmlElement, name: &str) -> Option<&'a str> {
    (el.attrs.iter().find(|(k, _)| k == name)).map(|(_, v)| v.as_str())
}

/// Sets attribute `name`, or takes it away.
pub(super) fn set_attr(el: &mut XmlElement, name: &str, value: Option<String>) {
    match (value, el.attrs.iter().position(|(k, _)| k == name)) {
        (Some(v), Some(i)) => el.attrs[i].1 = v,
        (Some(v), None) => el.attrs.push((name.to_owned(), v)),
        (None, Some(i)) => {
            el.attrs.remove(i);
        }
        (None, None) => {}
    }
}

pub(super) fn parse(xml: &str) -> Option<XmlElement> {
    bo_drawingml::dom::parse(xml.as_bytes(), "/drawing.xml").ok()
}

pub(super) fn to_text(el: &XmlElement) -> String {
    let mut out = String::new();
    bo_drawingml::dom::write_element(el, &mut out);
    out
}

/// Non-visual properties (§20.5.2.8 `cNvPr`) of an object.
pub(super) fn props_mut(obj: &mut XmlElement) -> Option<&mut XmlElement> {
    obj.children.iter_mut().find_map(|c| match c {
        XmlNode::Element(e) => find_mut(e, "cNvPr"),
        XmlNode::Text(_) => None,
    })
}

/// Name (§20.5.2.8 `cNvPr@name`) of an object.
pub(super) fn name(obj: &XmlElement) -> Option<&str> {
    attr(elements(obj).find_map(|e| find(e, "cNvPr"))?, "name")
}

/// Transform (§20.1.7.6 `xfrm`) of an object.
pub(super) fn frame(obj: &XmlElement) -> Option<&XmlElement> {
    if local(&obj.name) == "graphicFrame" {
        return find(obj, "xfrm");
    }
    elements(obj)
        .find(|e| matches!(local(&e.name), "spPr" | "grpSpPr"))
        .and_then(|p| find(p, "xfrm"))
}

/// The shape whose text an object shows: itself, or the only one of a group.
fn text_shape(obj: &XmlElement) -> Option<&XmlElement> {
    match local(&obj.name) {
        "sp" => Some(obj),
        "grpSp" => {
            let mut inner = elements(obj)
                .filter(|e| matches!(local(&e.name), "sp" | "grpSp" | "pic" | "cxnSp"));
            let one = inner.next()?;
            (inner.next().is_none() && local(&one.name) == "sp").then_some(one)
        }
        _ => None,
    }
}

fn text_shape_mut(obj: &mut XmlElement) -> Option<&mut XmlElement> {
    text_shape(obj)?;
    if local(&obj.name) == "sp" {
        return Some(obj);
    }
    find_mut(obj, "sp")
}

/// Text body (§20.5.2.35 `txBody`) of an object that may have one.
pub(super) fn body(obj: &XmlElement) -> Option<&XmlElement> {
    find(text_shape(obj)?, "txBody")
}

/// Whether `obj` takes text (a picture, a line or a group of several objects does not).
pub(super) fn takes_text(obj: &XmlElement) -> bool {
    text_shape(obj).is_some_and(|sp| {
        // §20.1.2.2.34 spLocks@noTextEdit.
        !elements(sp)
            .filter_map(|e| find(e, "cNvSpPr"))
            .filter_map(|e| find(e, "spLocks"))
            .any(|l| matches!(attr(l, "noTextEdit"), Some("1" | "true")))
    })
}

fn plain(el: &XmlElement) -> String {
    find(el, "t").map_or(String::new(), |t| {
        t.children
            .iter()
            .filter_map(|c| match c {
                XmlNode::Text(s) => Some(s.as_str()),
                XmlNode::Element(_) => None,
            })
            .collect()
    })
}

/// A line break inside a paragraph (§21.1.2.2.1 `br`) in the text of a shape.
pub(super) const LINE: char = '\u{b}';

/// The text of a body: a paragraph per line, [`LINE`] for a break inside one.
pub(super) fn text_of(body: &XmlElement) -> String {
    let paras: Vec<String> = elements(body)
        .filter(|p| local(&p.name) == "p")
        .map(|p| {
            elements(p)
                .map(|e| match local(&e.name) {
                    "r" | "fld" => plain(e),
                    "br" => LINE.to_string(),
                    _ => String::new(),
                })
                .collect()
        })
        .collect();
    paras.join("\n")
}

/// Where a character of the text comes from.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// Run, field or line break of the list.
    Run(usize),
    /// The end of the paragraph with this number.
    End(usize),
    /// Typed.
    New,
}

/// Replaces the text of an object; what did not change keeps its runs, and what was typed takes
/// the format of the character before it. `false`: the object takes no text.
pub(super) fn set_text(obj: &mut XmlElement, text: &str) -> bool {
    if !takes_text(obj) {
        return false;
    }
    let Some(sp) = text_shape_mut(obj) else {
        return false;
    };
    if find(sp, "txBody").is_none() {
        // What the reference gives a shape that gets its first text.
        let a = find(sp, "spPr")
            .and_then(|p| elements(p).next())
            .map_or_else(|| "a:x".to_owned(), |e| e.name.clone());
        let el = |name: &str, attrs: &[(&str, &str)]| XmlElement {
            name: named_as(&a, name),
            attrs: (attrs.iter())
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            children: Vec::new(),
        };
        let mut p = el("p", &[]);
        p.children
            .push(XmlNode::Element(el("pPr", &[("algn", "l")])));
        let props = [
            ("vertOverflow", "clip"),
            ("horzOverflow", "clip"),
            ("rtlCol", "0"),
            ("anchor", "t"),
        ];
        sp.children.push(XmlNode::Element(XmlElement {
            name: named_as(&sp.name, "txBody"),
            attrs: Vec::new(),
            children: [el("bodyPr", &props), el("lstStyle", &[]), p]
                .map(XmlNode::Element)
                .into(),
        }));
    }
    let Some(body) = find_mut(sp, "txBody") else {
        return false;
    };
    let old: Vec<XmlElement> = elements(body)
        .filter(|e| local(&e.name) == "p")
        .cloned()
        .collect();
    let p_name = old.first().map_or_else(
        || find(body, "bodyPr").map_or_else(|| "a:p".to_owned(), |b| named_as(&b.name, "p")),
        |p| p.name.clone(),
    );
    let mut runs: Vec<&XmlElement> = Vec::new();
    let mut was: Vec<(char, Source)> = Vec::new();
    for (n, p) in old.iter().enumerate() {
        if n > 0 {
            was.push(('\n', Source::End(n - 1)));
        }
        for e in elements(p) {
            let shown = match local(&e.name) {
                "r" | "fld" => plain(e),
                "br" => LINE.to_string(),
                _ => continue,
            };
            was.extend(shown.chars().map(|c| (c, Source::Run(runs.len()))));
            runs.push(e);
        }
    }
    let new: Vec<char> = text.chars().filter(|c| *c != '\r').collect();
    let head = (was.iter().zip(&new))
        .take_while(|((a, _), b)| a == *b)
        .count();
    let tail = (was[head..].iter().rev().zip(new[head..].iter().rev()))
        .take_while(|((a, _), b)| a == *b)
        .count();
    let mut now: Vec<(char, Source)> = was[..head].to_vec();
    now.extend(
        new[head..new.len() - tail]
            .iter()
            .map(|c| (*c, Source::New)),
    );
    now.extend_from_slice(&was[was.len() - tail..]);

    // The run typed text looks like: the one before it, else the one after it.
    let format_of = |i: usize| -> Option<&XmlElement> {
        let run = |s: &(char, Source)| match s {
            (c, Source::Run(r)) if *c != LINE => Some(runs[*r]),
            _ => None,
        };
        (now[..i].iter().rev().take_while(|(c, _)| *c != '\n'))
            .find_map(run)
            .or_else(|| {
                now[i..]
                    .iter()
                    .take_while(|(c, _)| *c != '\n')
                    .find_map(run)
            })
            .or_else(|| now[..i].iter().rev().find_map(run))
    };
    let part = |p: &XmlElement, name: &str| find(p, name).cloned().map(XmlNode::Element);
    let start = |para: usize| XmlElement {
        name: p_name.clone(),
        attrs: Vec::new(),
        children: (old.get(para))
            .and_then(|p| part(p, "pPr"))
            .into_iter()
            .collect(),
    };
    let finish = |mut p: XmlElement, para: usize| {
        p.children
            .extend(old.get(para).and_then(|o| part(o, "endParaRPr")));
        XmlNode::Element(p)
    };
    let mut paras = Vec::new();
    let (mut para, mut p) = (0, start(0));
    let mut i = 0;
    while i < now.len() {
        let (c, source) = now[i];
        if c == '\n' {
            paras.push(finish(p, para));
            if let Source::End(n) = source {
                para = n + 1;
            }
            p = start(para);
            i += 1;
            continue;
        }
        let len = if c == LINE {
            1
        } else {
            (now[i..].iter())
                .take_while(|(c, s)| *s == source && *c != '\n' && *c != LINE)
                .count()
        };
        let piece: String = now[i..i + len].iter().map(|(c, _)| *c).collect();
        let whole = match source {
            Source::Run(r) if c == LINE || plain(runs[r]) == piece => Some(runs[r].clone()),
            _ => None,
        };
        p.children.push(XmlNode::Element(whole.unwrap_or_else(|| {
            let like = match source {
                Source::Run(r) => Some(runs[r]),
                _ => format_of(i),
            };
            // §21.1.2.3.9 rPr; an empty paragraph keeps its look in §21.1.2.2.3 endParaRPr.
            let look = like
                .and_then(|r| find(r, "rPr"))
                .or_else(|| (old.get(para)).and_then(|o| find(o, "endParaRPr")));
            let props = look.map_or_else(
                || XmlElement {
                    name: named_as(&p_name, "rPr"),
                    attrs: vec![
                        ("lang".into(), "en-US".into()),
                        ("sz".into(), "1100".into()),
                    ],
                    children: Vec::new(),
                },
                |r| XmlElement {
                    name: named_as(&p_name, "rPr"),
                    ..r.clone()
                },
            );
            let mut children = vec![XmlNode::Element(props)];
            if c != LINE {
                children.push(XmlNode::Element(XmlElement {
                    name: named_as(&p_name, "t"),
                    attrs: Vec::new(),
                    children: vec![XmlNode::Text(piece.clone())],
                }));
            }
            XmlElement {
                name: named_as(&p_name, if c == LINE { "br" } else { "r" }),
                attrs: Vec::new(),
                children,
            }
        })));
        i += len;
    }
    paras.push(finish(p, para));
    body.children
        .retain(|c| !matches!(c, XmlNode::Element(e) if local(&e.name) == "p"));
    body.children.extend(paras);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(body: &str) -> XmlElement {
        parse(&format!(
            r#"<xdr:sp macro=""><xdr:nvSpPr><xdr:cNvPr id="2" name="R"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm/></xdr:spPr>{body}</xdr:sp>"#
        ))
        .unwrap()
    }

    fn after(body: &str, text: &str) -> String {
        let mut s = shape(body);
        assert!(set_text(&mut s, text));
        assert_eq!(text_of(super::body(&s).unwrap()), text);
        let x = to_text(&s);
        x[x.find("<a:p>").unwrap()..x.rfind("</xdr:txBody>").unwrap()].to_owned()
    }

    // ECMA-376 Part 1, §21.1.2.2.6 p, §21.1.2.3.8 r, §21.1.2.2.1 br, §21.1.2.2.4 fld.
    #[test]
    fn unchanged_text_keeps_its_runs() {
        let body = r#"<xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr b="1"/><a:t>ab</a:t></a:r><a:r><a:rPr i="1"/><a:t>cd</a:t></a:r></a:p><a:p><a:pPr algn="r"/><a:fld id="{1}" type="x"><a:rPr/><a:t>7</a:t></a:fld><a:br/><a:r><a:t>e</a:t></a:r></a:p></xdr:txBody>"#;
        let same = after(body, "abcd\n7\u{b}e");
        assert!(body.contains(&same), "{same}");
        // Typed in the middle of a run: bold as the letter before it.
        let x = after(body, "aXbcd\n7\u{b}e");
        assert!(
            x.contains(r#"<a:r><a:rPr b="1"/><a:t>X</a:t></a:r>"#),
            "{x}"
        );
        assert!(x.contains(r#"<a:rPr i="1"/><a:t>cd</a:t>"#), "{x}");
        assert!(x.contains(r#"<a:fld id="{1}" type="x">"#), "{x}");
        // A new paragraph is aligned as the one it was split from.
        let x = after(body, "ab\ncd\n7\u{b}e");
        assert_eq!(x.matches(r#"algn="ctr""#).count(), 2, "{x}");
        assert_eq!(x.matches(r#"algn="r""#).count(), 1, "{x}");
        // Joined paragraphs take the first one's.
        let x = after(body, "abcd7\u{b}e");
        assert_eq!(x.matches("<a:p>").count(), 1, "{x}");
        assert!(x.contains(r#"algn="ctr""#), "{x}");
        assert_eq!(after(body, "").matches("<a:p>").count(), 1);
    }

    #[test]
    fn the_first_text_of_a_shape() {
        let x = after("", "Một & hai");
        assert!(x.contains(r#"<a:pPr algn="l"/>"#), "{x}");
        assert!(
            x.contains(r#"<a:rPr lang="en-US" sz="1100"/><a:t>Một &amp; hai</a:t>"#),
            "{x}"
        );
        // An empty paragraph says how its text will look.
        let empty = r#"<xdr:txBody><a:bodyPr/><a:p><a:endParaRPr sz="2000"/></a:p></xdr:txBody>"#;
        let x = after(empty, "a");
        assert!(x.contains(r#"<a:rPr sz="2000"/><a:t>a</a:t>"#), "{x}");
    }

    #[test]
    fn pictures_lines_and_groups_take_no_text() {
        for xml in [
            "<xdr:pic><xdr:spPr/></xdr:pic>",
            "<xdr:cxnSp><xdr:spPr/></xdr:cxnSp>",
            "<xdr:grpSp><xdr:sp/><xdr:sp/></xdr:grpSp>",
        ] {
            assert!(!set_text(&mut parse(xml).unwrap(), "a"), "{xml}");
        }
        // A shape this app inserted is alone in its group.
        let mut one = parse("<xdr:grpSp><xdr:grpSpPr/><xdr:sp><xdr:spPr/></xdr:sp></xdr:grpSp>");
        assert!(set_text(one.as_mut().unwrap(), "a"));
    }
}
