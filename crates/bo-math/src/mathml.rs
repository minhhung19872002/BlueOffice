//! Presentation MathML (W3C MathML 3.0, chapter 3; the content of an ODF formula object, ODF 1.3
//! Part 3, §14.5 `math:math`) ↔ [`Node`] tree.
//!
//! [`to_mathml`] keeps the equation as Office Math beside the MathML, in an annotation
//! (MathML 3.0, §5.1.3 `semantics`) other programs pass over, so that [`from_mathml`] gives
//! back exactly what was written.

use crate::{from_omml, to_omml, Node, Pr, RunPr, Style};
use bo_model::slide::{XmlElement, XmlNode};
use std::fmt::Write;

/// The MathML namespace.
pub const NS: &str = "http://www.w3.org/1998/Math/MathML";
/// `encoding` of the annotation with the Office Math.
const OMML: &str = "application/vnd.openxmlformats-officedocument.oMath+xml";
/// Nesting followed at most this deep.
const MAX_DEPTH: usize = 64;
/// U+2061 FUNCTION APPLICATION.
const APPLY: char = '\u{2061}';

/// `math` for `nodes`, as a document of its own.
#[must_use]
pub fn to_mathml(nodes: &[Node]) -> String {
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><math xmlns="{NS}" display="block"><semantics>"#
    );
    row(&mut s, nodes);
    let _ = write!(
        s,
        r#"<annotation encoding="{OMML}">{}</annotation></semantics></math>"#,
        esc(&to_omml(nodes))
    );
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// One element for `nodes`.
fn row(s: &mut String, nodes: &[Node]) {
    s.push_str("<mrow>");
    for n in nodes {
        write(s, n);
    }
    s.push_str("</mrow>");
}

fn mo(s: &mut String, attrs: &str, c: char) {
    let _ = write!(s, "<mo{attrs}>{}</mo>", esc(&c.to_string()));
}

/// An element with the arguments `args`.
fn wrap(s: &mut String, tag: &str, attrs: &str, args: &[&[Node]]) {
    let _ = write!(s, "<{tag}{attrs}>");
    for a in args {
        row(s, a);
    }
    let _ = write!(s, "</{tag}>");
}

/// Letters, numbers and operators (§3.2 token elements).
fn tokens(s: &mut String, text: &str, style: Style) {
    if style == Style::Normal {
        let _ = write!(s, "<mtext>{}</mtext>", esc(text));
        return;
    }
    let c: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let from = i;
        let while_ = |mut i: usize, ok: &dyn Fn(char) -> bool| {
            while c.get(i).is_some_and(|c| ok(*c)) {
                i += 1;
            }
            i
        };
        if c[i].is_ascii_digit() {
            i = while_(i, &|c| c.is_ascii_digit() || c == '.');
            let n: String = c[from..i].iter().collect();
            let _ = write!(s, "<mn>{n}</mn>");
        } else if c[i].is_alphabetic() {
            i = if style == Style::Upright {
                while_(i, &char::is_alphabetic)
            } else {
                i + 1
            };
            let v: String = c[from..i].iter().collect();
            let kind = if style == Style::Upright {
                r#" mathvariant="normal""#
            } else {
                ""
            };
            let _ = write!(s, "<mi{kind}>{}</mi>", esc(&v));
        } else if c[i].is_whitespace() {
            i = while_(i, &char::is_whitespace);
            s.push_str(r#"<mspace width="0.25em"/>"#);
        } else {
            mo(s, "", c[i]);
            i += 1;
        }
    }
}

/// A combining accent and the character that shows it on its own.
const ACCENTS: [(char, char); 12] = [
    ('\u{302}', '^'),
    ('\u{303}', '~'),
    ('\u{304}', '¯'),
    ('\u{305}', '¯'),
    ('\u{307}', '˙'),
    ('\u{308}', '¨'),
    ('\u{301}', '´'),
    ('\u{300}', '`'),
    ('\u{306}', '˘'),
    ('\u{30C}', 'ˇ'),
    ('\u{20D7}', '→'),
    ('\u{20D6}', '←'),
];

fn integral(c: char) -> bool {
    ('∫'..='∳').contains(&c)
}

/// The value of a property (`m:chr`, `m:pos`, …) of a structure.
fn value<'a>(pr: &'a Pr, name: &str) -> Option<&'a str> {
    let k = pr.kids.iter().find(|k| k.local() == name)?;
    let (_, v) = k
        .attrs
        .iter()
        .find(|(k, _)| k.rsplit(':').next() == Some("val"))?;
    Some(v)
}

fn write(s: &mut String, n: &Node) {
    match n {
        Node::Run(t, style, _) => tokens(s, t, *style),
        Node::Frac { num, den, bar, .. } => {
            let line = if *bar { "" } else { r#" linethickness="0""# };
            wrap(s, "mfrac", line, &[num, den]);
        }
        Node::Scripts { base, sub, sup, .. } => match (sub, sup) {
            (Some(a), Some(b)) => wrap(s, "msubsup", "", &[base, a, b]),
            (Some(a), None) => wrap(s, "msub", "", &[base, a]),
            (None, Some(b)) => wrap(s, "msup", "", &[base, b]),
            (None, None) => row(s, base),
        },
        Node::Rad { deg, body, .. } => match deg.as_ref().filter(|d| !d.is_empty()) {
            Some(d) => wrap(s, "mroot", "", &[body, d]),
            None => wrap(s, "msqrt", "", &[body]),
        },
        Node::Nary {
            chr,
            sub,
            sup,
            body,
            ..
        } => {
            s.push_str("<mrow>");
            let beside = integral(*chr);
            let tag = match (sub.is_some(), sup.is_some(), beside) {
                (true, true, true) => Some("msubsup"),
                (true, true, false) => Some("munderover"),
                (true, false, true) => Some("msub"),
                (true, false, false) => Some("munder"),
                (false, true, true) => Some("msup"),
                (false, true, false) => Some("mover"),
                (false, false, _) => None,
            };
            if let Some(t) = tag {
                let _ = write!(s, "<{t}>");
            }
            mo(s, "", *chr);
            for a in [sub, sup].into_iter().flatten() {
                row(s, a);
            }
            if let Some(t) = tag {
                let _ = write!(s, "</{t}>");
            }
            row(s, body);
            s.push_str("</mrow>");
        }
        Node::Delim {
            open,
            close,
            parts,
            pr,
        } => {
            let between = value(pr, "sepChr").map_or(Some('|'), |v| v.chars().next());
            s.push_str("<mrow>");
            if let Some(c) = open {
                mo(s, r#" fence="true" form="prefix""#, *c);
            }
            for (i, p) in parts.iter().enumerate() {
                if let Some(c) = between.filter(|_| i > 0) {
                    mo(s, r#" separator="true""#, c);
                }
                row(s, p);
            }
            if let Some(c) = close {
                mo(s, r#" fence="true" form="postfix""#, *c);
            }
            s.push_str("</mrow>");
        }
        Node::Func { name, arg, .. } => {
            s.push_str("<mrow>");
            row(s, name);
            mo(s, "", APPLY);
            row(s, arg);
            s.push_str("</mrow>");
        }
        Node::Limit {
            base, lim, upper, ..
        } => wrap(s, if *upper { "mover" } else { "munder" }, "", &[base, lim]),
        Node::Matrix(rows, _) => {
            s.push_str("<mtable>");
            for r in rows {
                s.push_str("<mtr>");
                for c in r {
                    wrap(s, "mtd", "", &[c]);
                }
                s.push_str("</mtr>");
            }
            s.push_str("</mtable>");
        }
        Node::EqArray(rows, _) => {
            s.push_str(r#"<mtable columnalign="left">"#);
            for r in rows {
                s.push_str("<mtr>");
                wrap(s, "mtd", "", &[r]);
                s.push_str("</mtr>");
            }
            s.push_str("</mtable>");
        }
        Node::Accent { chr, base, .. } => {
            let shown = ACCENTS
                .iter()
                .find(|(c, _)| c == chr)
                .map_or(*chr, |(_, c)| *c);
            s.push_str(r#"<mover accent="true">"#);
            row(s, base);
            mo(s, r#" stretchy="false""#, shown);
            s.push_str("</mover>");
        }
        Node::Bar { top, base, .. } => {
            let tag = if *top { "mover" } else { "munder" };
            let _ = write!(s, "<{tag}>");
            row(s, base);
            mo(s, r#" stretchy="true""#, '\u{AF}');
            let _ = write!(s, "</{tag}>");
        }
        Node::GroupChr { base, pr } => {
            // ECMA-376 Part 1, §22.1.2 groupChr: a brace below unless said otherwise.
            let c = value(pr, "chr").and_then(|v| v.chars().next());
            let tag = if value(pr, "pos") == Some("top") {
                "mover"
            } else {
                "munder"
            };
            let _ = write!(s, "<{tag}>");
            row(s, base);
            mo(s, r#" stretchy="true""#, c.unwrap_or('⏟'));
            let _ = write!(s, "</{tag}>");
        }
        Node::Boxed { base, .. } => row(s, base),
        Node::BorderBox { base, .. } => wrap(s, "menclose", r#" notation="box""#, &[base]),
        Node::Phantom { base, .. } => wrap(s, "mphantom", "", &[base]),
        Node::PreScripts { sub, sup, base, .. } => {
            s.push_str("<mmultiscripts>");
            row(s, base);
            s.push_str("<mprescripts/>");
            row(s, sub);
            row(s, sup);
            s.push_str("</mmultiscripts>");
        }
    }
}

/// The equation of a MathML document; `None` when there is none.
#[must_use]
pub fn from_mathml(xml: &str) -> Option<Vec<Node>> {
    let el = bo_drawingml::dom::parse(xml.as_bytes(), "/content.xml").ok()?;
    if el.local() != "math" {
        return None;
    }
    if let Some(own) = own(&el) {
        return Some(own);
    }
    Some(crate::unicode_math::merge(list(&args(&el), 0))).filter(|n| !n.is_empty())
}

/// The Office Math kept in the annotation.
fn own(el: &XmlElement) -> Option<Vec<Node>> {
    let s = el.elements().find(|e| e.local() == "semantics")?;
    let a = s
        .elements()
        .find(|e| e.local() == "annotation" && e.attr("encoding") == Some(OMML))?;
    from_omml(&text(a))
}

fn text(el: &XmlElement) -> String {
    let all: String = el
        .children
        .iter()
        .filter_map(|c| match c {
            XmlNode::Text(t) => Some(t.as_str()),
            XmlNode::Element(_) => None,
        })
        .collect();
    all.trim().to_owned()
}

fn args(el: &XmlElement) -> Vec<&XmlElement> {
    el.elements()
        .filter(|e| !matches!(e.local(), "annotation" | "annotation-xml"))
        .collect()
}

fn made(text: impl Into<String>, style: Style) -> Node {
    Node::Run(text.into(), style, RunPr::default())
}

/// The single character of an operator.
fn operator(el: &XmlElement) -> Option<char> {
    if el.local() != "mo" {
        return None;
    }
    let t = text(el);
    let mut c = t.chars();
    c.next().filter(|_| c.next().is_none())
}

fn closing(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '⟨' | '〈' => '⟩',
        '⌊' => '⌋',
        '⌈' => '⌉',
        _ => return None,
    })
}

/// Whether the operator ends what `open` starts.
fn closes(open: char, c: char) -> bool {
    closing(open) == Some(c) || (matches!(open, '⟨' | '〈') && c == '〉')
}

/// The large operator an element is, alone or with its limits.
fn large(el: &XmlElement) -> Option<(char, &str, Vec<&XmlElement>)> {
    let is = |c: char| integral(c) || "∑∏∐⋃⋂⋁⋀⨁⨂⨀⨆⨄".contains(c);
    if let Some(c) = operator(el).filter(|c| is(*c)) {
        return Some((c, "", Vec::new()));
    }
    let tag = el.local();
    if !matches!(
        tag,
        "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover"
    ) {
        return None;
    }
    let a = args(el);
    let mut first = *a.first()?;
    // LibreOffice puts the operator in a row of its own.
    while first.local() == "mrow" && first.elements().count() == 1 {
        first = first.elements().next()?;
    }
    let c = operator(first).filter(|c| is(*c))?;
    Some((c, tag, a))
}

/// A row: brackets with what is in them, large operators and functions with what follows.
fn list(els: &[&XmlElement], depth: usize) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    if depth > MAX_DEPTH {
        return out;
    }
    let mut i = 0;
    while i < els.len() {
        let el = els[i];
        i += 1;
        if let Some(open) = operator(el).filter(|c| closing(*c).is_some()) {
            let mut level = 0usize;
            let end = els[i..].iter().position(|e| match operator(e) {
                Some(c) if c == open => {
                    level += 1;
                    false
                }
                Some(c) if closes(open, c) && level > 0 => {
                    level -= 1;
                    false
                }
                Some(c) => closes(open, c),
                None => false,
            });
            if let Some(n) = end {
                out.push(Node::Delim {
                    open: Some(open),
                    close: closing(open),
                    parts: vec![list(&els[i..i + n], depth + 1)],
                    pr: Pr::default(),
                });
                i += n + 1;
                continue;
            }
        }
        // MathML does not say how far the operand goes: what follows up to a sign of relation.
        if let Some((chr, tag, a)) = large(el) {
            let end = els[i..]
                .iter()
                .position(|e| operator(e).is_some_and(|c| "=<>≤≥≠≈≡→⇒,;".contains(c)))
                .unwrap_or(els.len() - i);
            let at = |k: usize| a.get(k).map(|e| arg(e, depth));
            let (sub, sup) = match tag {
                "msub" | "munder" => (at(1), None),
                "msup" | "mover" => (None, at(1)),
                "" => (None, None),
                _ => (at(1), at(2)),
            };
            out.push(Node::Nary {
                chr,
                sub,
                sup,
                body: list(&els[i..i + end], depth + 1),
                pr: Pr::default(),
            });
            i += end;
            continue;
        }
        // A name, U+2061 and its argument.
        if operator(el) == Some(APPLY) {
            if let (Some(name), Some(e)) = (out.pop(), els.get(i)) {
                out.push(Node::Func {
                    name: vec![name],
                    arg: arg(e, depth),
                    pr: Pr::default(),
                });
                i += 1;
            }
            continue;
        }
        out.extend(node(el, depth));
    }
    out
}

/// An argument: a row without the row around it.
fn arg(el: &XmlElement, depth: usize) -> Vec<Node> {
    crate::unicode_math::merge(node(el, depth + 1))
}

fn node(el: &XmlElement, depth: usize) -> Vec<Node> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let a = args(el);
    let at = |k: usize| a.get(k).map_or_else(Vec::new, |e| arg(e, depth));
    let pr = Pr::default();
    vec![match el.local() {
        "mi" => {
            let t = text(el);
            let upright = el.attr("mathvariant") == Some("normal")
                || (el.attr("mathvariant").is_none() && t.chars().count() > 1);
            made(t, if upright { Style::Upright } else { Style::Math })
        }
        "mn" | "mo" => made(text(el), Style::Math),
        "mtext" | "ms" => made(text(el), Style::Normal),
        "mspace" => made(" ", Style::Math),
        "mfrac" => {
            let line = el.attr("linethickness").unwrap_or("1").trim();
            Node::Frac {
                num: at(0),
                den: at(1),
                bar: !line.starts_with('0') || line.starts_with("0."),
                pr,
            }
        }
        tag @ ("msub" | "msup" | "msubsup") => Node::Scripts {
            base: at(0),
            sub: (tag != "msup").then(|| at(1)),
            sup: (tag != "msub")
                .then(|| at(a.len().saturating_sub(1)))
                .filter(|_| a.len() > 1),
            pr,
        },
        "msqrt" => Node::Rad {
            deg: None,
            body: crate::unicode_math::merge(list(&a, depth + 1)),
            pr,
        },
        "mroot" => Node::Rad {
            deg: Some(at(1)),
            body: at(0),
            pr,
        },
        "munderover" => Node::Limit {
            base: vec![Node::Limit {
                base: at(0),
                lim: at(1),
                upper: false,
                pr: Pr::default(),
            }],
            lim: at(2),
            upper: true,
            pr,
        },
        tag @ ("munder" | "mover") => {
            let top = tag == "mover";
            let mark = a.get(1).and_then(|e| operator(e));
            let accent = mark.and_then(|m| ACCENTS.iter().find(|(_, c)| *c == m));
            match (mark, accent) {
                (Some('\u{AF}' | '\u{203E}' | '_' | '\u{332}'), _)
                    if el.attr("accent") != Some("true") =>
                {
                    Node::Bar {
                        top,
                        base: at(0),
                        pr,
                    }
                }
                (_, Some((c, _))) if top => Node::Accent {
                    chr: *c,
                    base: at(0),
                    pr,
                },
                (Some(c @ ('⏞' | '⏟' | '⎴' | '⎵')), _) => {
                    let set = |name: &str, v: String| XmlElement {
                        name: name.to_owned(),
                        attrs: vec![("m:val".to_owned(), v)],
                        children: Vec::new(),
                    };
                    Node::GroupChr {
                        base: at(0),
                        pr: Pr {
                            kids: vec![
                                set("m:chr", c.to_string()),
                                set("m:pos", if top { "top" } else { "bot" }.to_owned()),
                            ],
                            read: None,
                        },
                    }
                }
                _ => Node::Limit {
                    base: at(0),
                    lim: at(1),
                    upper: top,
                    pr,
                },
            }
        }
        "mfenced" => {
            let c = |name: &str, d: char| match el.attr(name) {
                None => Some(d),
                Some(v) => v.trim().chars().next(),
            };
            Node::Delim {
                open: c("open", '('),
                close: c("close", ')'),
                parts: a.iter().map(|e| arg(e, depth)).collect(),
                pr,
            }
        }
        "mtable" => {
            let rows: Vec<Vec<Vec<Node>>> = a
                .iter()
                .map(|r| {
                    let cells = args(r);
                    // §3.5.3 mlabeledtr: its first cell is the label.
                    let skip = usize::from(r.local() == "mlabeledtr");
                    cells.iter().skip(skip).map(|c| arg(c, depth)).collect()
                })
                .collect();
            if el.attr("columnalign") == Some("left") && rows.iter().all(|r| r.len() == 1) {
                Node::EqArray(rows.into_iter().flatten().collect(), pr)
            } else {
                Node::Matrix(rows, pr)
            }
        }
        "menclose" if el.attr("notation").is_some_and(|n| n.contains("box")) => Node::BorderBox {
            base: crate::unicode_math::merge(list(&a, depth + 1)),
            pr,
        },
        "mphantom" => Node::Phantom {
            base: crate::unicode_math::merge(list(&a, depth + 1)),
            pr,
        },
        "mmultiscripts" if a.get(1).is_some_and(|e| e.local() == "mprescripts") => {
            Node::PreScripts {
                sub: at(2),
                sup: at(3),
                base: at(0),
                pr,
            }
        }
        "none" | "mprescripts" | "maligngroup" | "malignmark" => return Vec::new(),
        // `mrow`, `mstyle`, `semantics`, `mtd` and what else only groups.
        _ => return list(&a, depth + 1),
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tree(linear: &str) -> Vec<Node> {
        crate::unicode_math::parse(linear)
    }

    /// The MathML without the annotation.
    fn plain(nodes: &[Node]) -> String {
        let s = to_mathml(nodes);
        let (head, _) = s.split_once("<annotation").unwrap();
        format!("{head}</semantics></math>")
    }

    #[test]
    fn what_is_written_reads_back_exactly() {
        for l in ["x=(-b±√(b^2-4ac))/2a", "∑_(i=1)^n▒i^2", "sin⁡x+a_1"] {
            let n = tree(l);
            let back = from_mathml(&to_mathml(&n)).unwrap();
            assert_eq!(to_omml(&back), to_omml(&n), "{l}");
        }
    }

    #[test]
    fn the_mathml_alone_says_the_equation() {
        for l in [
            "x=(-b±√(b^2-4ac))/2a",
            "∑_(i=1)^n▒i^2",
            "∫_0^1▒f",
            "a_1^2+(x+y)",
        ] {
            let n = tree(l);
            let back = from_mathml(&plain(&n)).unwrap();
            assert_eq!(crate::to_linear(&back), crate::to_linear(&n), "{l}");
        }
    }

    #[test]
    fn mathml_of_another_program() {
        let xml = r#"<math xmlns="http://www.w3.org/1998/Math/MathML" display="block"><semantics><mrow><mi>E</mi><mo stretchy="false">=</mo><mrow><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></mrow></mrow><annotation encoding="StarMath 5.0">E = m c^2</annotation></semantics></math>"#;
        let n = from_mathml(xml).unwrap();
        assert_eq!(crate::to_linear(&n), crate::to_linear(&tree("E=mc^2")));
        assert!(from_mathml("<html/>").is_none());
        assert!(from_mathml("<math>").is_none());
        // Elements without their arguments.
        for t in [
            "msub",
            "msup",
            "msubsup",
            "mfrac",
            "munderover",
            "mroot",
            "mover",
            "mtable",
        ] {
            let _ = from_mathml(&format!("<math><{t}/><mi>x</mi></math>"));
        }
    }
}
