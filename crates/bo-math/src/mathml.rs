//! Equations as presentation MathML (MathML 3.0, chapter 3), the form `OpenDocument` keeps them in
//! (ODF 1.3 Part 3, §14.5 math:math), and back to Office Math (ECMA-376 Part 1, §22.1).
//!
//! What MathML has no element for (run properties, control properties, alignment marks) stays in an
//! `annotation` with the original markup; it is read back only while the presentation next to it is
//! still the one it was written with, so an equation edited by another application is what that
//! application made of it.

use crate::omml::{node_managed, run_managed, sigs, to_omml};
use crate::{Node, Pr, RunPr, Style};
use bo_model::slide::{XmlElement, XmlNode};
use std::fmt::Write as _;

/// The MathML namespace.
pub const NS: &str = "http://www.w3.org/1998/Math/MathML";

/// `encoding` of the annotation that keeps the Office Math zone.
const OMML: &str = "application/vnd.openxmlformats-officedocument.math+xml";

/// Characters that grow with what they enclose unless told otherwise.
const FENCES: &str = "()[]{}|‖∣∥⟨⟩⌊⌋⌈⌉⟦⟧";

/// n-ary operators (§22.1.2.70 nary).
const NARY: &str = "∫∬∭⨌∮∯∰∱∲∳∑∏∐⋃⋂⋁⋀⨁⨂⨀⨄⨆";

/// Accents: the combining character of Office Math and the spacing one of MathML.
const ACCENTS: &[(char, char)] = &[
    ('\u{302}', '^'),
    ('\u{303}', '~'),
    ('\u{304}', '¯'),
    ('\u{306}', '˘'),
    ('\u{307}', '˙'),
    ('\u{308}', '¨'),
    ('\u{301}', '´'),
    ('\u{300}', '`'),
    ('\u{30C}', 'ˇ'),
    ('\u{20D7}', '→'),
    ('\u{20D6}', '←'),
    ('\u{20E1}', '↔'),
];

/// Deepest structure read; what is deeper is left out.
const MAX_DEPTH: usize = 100;

// ------------------------------------------------------------------------------------- write

/// The equations of a zone: one per `m:oMath` (§22.1.2.77) of an `m:oMathPara` (§22.1.2.78).
fn zones(omml: &str) -> Option<(bool, Vec<Vec<Node>>)> {
    let el = bo_drawingml::dom::parse(omml.as_bytes(), "/word/document.xml").ok()?;
    let display = el.local() == "oMathPara";
    let lines: Vec<Vec<Node>> = if display {
        el.elements()
            .filter(|e| e.local() == "oMath")
            .map(crate::read::zone)
            .collect()
    } else {
        vec![crate::read::zone(&el)]
    };
    (!lines.is_empty()).then_some((display, lines))
}

/// An `m:oMath` / `m:oMathPara` zone as a MathML document (`None` when it does not parse).
#[must_use]
pub fn to_mathml(omml: &str) -> Option<String> {
    let (display, lines) = zones(omml)?;
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<math xmlns=\"{NS}\" display=\"{}\"><semantics>",
        if display { "block" } else { "inline" }
    );
    if let [line] = lines.as_slice() {
        one(&mut s, line, false);
    } else {
        table(&mut s, "", lines.iter().map(std::slice::from_ref), false);
    }
    let _ = write!(
        s,
        "<annotation encoding=\"{OMML}\">{}</annotation></semantics></math>",
        esc(omml)
    );
    Some(s)
}

/// About how large a zone is, in units of its font size: width and height, for frames that need
/// a size before the equation is laid out.
#[must_use]
pub fn extent(omml: &str) -> (f64, f64) {
    let lines = zones(omml).map(|z| z.1).unwrap_or_default();
    let (w, h) = stacked(lines.iter().map(Vec::as_slice));
    (w.max(0.5), h.max(1.2))
}

fn beside<'a>(nodes: impl Iterator<Item = &'a Node>) -> (f64, f64) {
    nodes
        .map(node_extent)
        .fold((0.0, 1.2), |(w, h), (a, b)| (w + a, f64::max(h, b)))
}

fn stacked<'a>(rows: impl Iterator<Item = &'a [Node]>) -> (f64, f64) {
    rows.map(|r| beside(r.iter()))
        .fold((0.0, 0.0), |(w, h), (a, b)| (f64::max(w, a), h + b))
}

fn node_extent(n: &Node) -> (f64, f64) {
    let of = |n: &[Node]| beside(n.iter());
    let opt = |n: &Option<Vec<Node>>| n.as_ref().map_or((0.0, 0.0), |n| of(n));
    match n {
        Node::Run(t, ..) => (t.chars().count() as f64 * 0.6, 1.2),
        Node::Frac { num, den, .. } => stacked([num.as_slice(), den].into_iter()),
        Node::Scripts { base, sub, sup, .. } => {
            let (b, d, u) = (of(base), opt(sub), opt(sup));
            (b.0 + f64::max(d.0, u.0) * 0.7, b.1 + (d.1 + u.1) * 0.35)
        }
        Node::Rad { deg, body, .. } => {
            let (d, b) = (opt(deg), of(body));
            (d.0 * 0.6 + b.0 + 0.8, b.1 + 0.2)
        }
        Node::Nary { sub, sup, body, .. } => {
            let (d, u, b) = (opt(sub), opt(sup), of(body));
            let w = f64::max(d.0, u.0) * 0.7;
            (
                f64::max(w, 1.0) + b.0,
                f64::max(b.1, 1.5 + (d.1 + u.1) * 0.7),
            )
        }
        Node::Delim { parts, .. } => {
            let (w, h) = beside(parts.iter().flatten());
            (w + 0.4 * (parts.len() + 1) as f64, h)
        }
        Node::Func { name, arg, .. } => beside(name.iter().chain(arg)),
        Node::Limit { base, lim, .. } => {
            let (b, l) = (of(base), of(lim));
            (f64::max(b.0, l.0 * 0.7), b.1 + l.1 * 0.7)
        }
        Node::Matrix(rows, _) => {
            let mut size = (0.0, 0.0);
            for r in rows {
                let (w, h) = beside(r.iter().flatten());
                size = (f64::max(size.0, w + r.len() as f64), size.1 + h);
            }
            size
        }
        Node::EqArray(rows, _) => stacked(rows.iter().map(Vec::as_slice)),
        Node::PreScripts { sub, sup, base, .. } => {
            let (d, u, b) = (of(sub), of(sup), of(base));
            (b.0 + f64::max(d.0, u.0) * 0.7, b.1 + 0.8)
        }
        Node::Accent { base, .. }
        | Node::Bar { base, .. }
        | Node::GroupChr { base, .. }
        | Node::Boxed { base, .. }
        | Node::BorderBox { base, .. }
        | Node::Phantom { base, .. } => {
            let (w, h) = of(base);
            (w + 0.2, h + 0.3)
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The value of the property `name` of a property element.
fn value<'a>(pr: &'a Pr, name: &str) -> Option<&'a str> {
    let kid = pr.kids.iter().find(|k| k.local() == name)?;
    kid.attrs
        .iter()
        .find(|(k, _)| k.rsplit(':').next() == Some("val"))
        .map(|(_, v)| v.as_str())
}

/// An on/off property (§22.9.2.7 `ST_OnOff`), `default` when it is absent.
fn flag(pr: &Pr, name: &str, default: bool) -> bool {
    if pr.kids.iter().any(|k| k.local() == name) {
        !matches!(value(pr, name), Some("0" | "off" | "false"))
    } else {
        default
    }
}

/// `nodes` as exactly one element (§3.1.3.2: the arguments of a schema are one element each).
/// `aligned`: in an equation array, where `&` marks an alignment point.
fn one(s: &mut String, nodes: &[Node], aligned: bool) {
    s.push_str("<mrow>");
    row(s, nodes, aligned);
    s.push_str("</mrow>");
}

fn row(s: &mut String, nodes: &[Node], aligned: bool) {
    for n in nodes {
        write(s, n, aligned);
    }
}

fn wrap(s: &mut String, tag: &str, args: &[&[Node]], aligned: bool) {
    let _ = write!(s, "<{tag}>");
    for a in args {
        one(s, a, aligned);
    }
    let _ = write!(s, "</{}>", tag.split(' ').next().unwrap_or(tag));
}

fn table<'a>(
    s: &mut String,
    attrs: &str,
    rows: impl Iterator<Item = &'a [Vec<Node>]>,
    aligned: bool,
) {
    let _ = write!(s, "<mtable{attrs}>");
    for r in rows {
        s.push_str("<mtr>");
        for c in r {
            s.push_str("<mtd>");
            row(s, c, aligned);
            s.push_str("</mtd>");
        }
        s.push_str("</mtr>");
    }
    s.push_str("</mtable>");
}

/// A fence of a delimiter structure.
fn fence(s: &mut String, c: Option<char>, form: &str) {
    if let Some(c) = c {
        let _ = write!(
            s,
            "<mo fence=\"true\" form=\"{form}\" stretchy=\"true\">{}</mo>",
            esc(&c.to_string())
        );
    }
}

/// §3.2.2 mathvariant of a run: `m:scr` (§22.1.2.106) and `m:sty` (§22.1.2.111).
fn variant(style: Style, pr: &RunPr) -> Option<&'static str> {
    let bold = value(&pr.math, "sty").is_some_and(|v| v.starts_with('b'));
    let sty = value(&pr.math, "sty").unwrap_or("i");
    Some(match (value(&pr.math, "scr").unwrap_or("roman"), bold) {
        ("script", false) => "script",
        ("script", true) => "bold-script",
        ("fraktur", false) => "fraktur",
        ("fraktur", true) => "bold-fraktur",
        ("double-struck", _) => "double-struck",
        ("monospace", _) => "monospace",
        ("sans-serif", _) => match sty {
            "p" => "sans-serif",
            "b" => "bold-sans-serif",
            "bi" => "sans-serif-bold-italic",
            _ => "sans-serif-italic",
        },
        (_, true) if sty == "bi" => "bold-italic",
        (_, true) => "bold",
        _ if style == Style::Upright => "normal",
        _ => return None,
    })
}

/// A run as token elements (§3.2): numbers, identifiers (one per letter unless upright),
/// operators, and text.
fn run(s: &mut String, text: &str, style: Style, pr: &RunPr, aligned: bool) {
    let hard = |t: &str| esc(&t.replace(' ', "\u{A0}"));
    if style == Style::Normal {
        let _ = write!(s, "<mtext>{}</mtext>", hard(text));
        return;
    }
    let v = variant(style, pr);
    let attr = v.map_or(String::new(), |v| format!(" mathvariant=\"{v}\""));
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let start = i;
        i += 1;
        let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
        let tag = if c.is_ascii_digit() {
            while digit(i) || (matches!(chars.get(i), Some('.' | ',')) && digit(i + 1)) {
                i += 1;
            }
            "mn"
        } else if c.is_alphabetic() {
            while style == Style::Upright && chars.get(i).is_some_and(|c| c.is_alphabetic()) {
                i += 1;
            }
            "mi"
        } else if c.is_whitespace() {
            while chars.get(i).is_some_and(|c| c.is_whitespace()) {
                i += 1;
            }
            "mtext"
        } else if aligned && c == '&' {
            continue;
        } else {
            "mo"
        };
        let t: String = chars[start..i].iter().collect();
        let _ = match tag {
            "mtext" => write!(s, "<mtext>{}</mtext>", hard(&t)),
            "mo" if FENCES.contains(c) => write!(s, "<mo stretchy=\"false\">{}</mo>", esc(&t)),
            "mo" => write!(s, "<mo>{}</mo>", esc(&t)),
            // A number is upright by itself.
            "mn" if v == Some("normal") => write!(s, "<mn>{t}</mn>"),
            _ => write!(s, "<{tag}{attr}>{}</{tag}>", esc(&t)),
        };
    }
}

fn write(s: &mut String, n: &Node, al: bool) {
    match n {
        Node::Run(t, style, pr) => run(s, t, *style, pr, al),
        // §3.3.2 mfrac
        Node::Frac { num, den, bar, pr } => match value(pr, "type") {
            Some("lin") => {
                one(s, num, al);
                s.push_str("<mo>/</mo>");
                one(s, den, al);
            }
            Some("skw") => wrap(s, "mfrac bevelled=\"true\"", &[num, den], al),
            _ if !bar => wrap(s, "mfrac linethickness=\"0\"", &[num, den], al),
            _ => wrap(s, "mfrac", &[num, den], al),
        },
        // §3.4.1 msub, §3.4.2 msup, §3.4.3 msubsup
        Node::Scripts { base, sub, sup, .. } => match (sub, sup) {
            (Some(b), Some(p)) => wrap(s, "msubsup", &[base, b, p], al),
            (Some(b), None) => wrap(s, "msub", &[base, b], al),
            (None, Some(p)) => wrap(s, "msup", &[base, p], al),
            (None, None) => one(s, base, al),
        },
        // §3.3.3 msqrt, mroot
        Node::Rad { deg, body, .. } => match deg {
            Some(d) => wrap(s, "mroot", &[body, d], al),
            None => wrap(s, "msqrt", &[body], al),
        },
        // §3.4 scripts and limits of a large operator; its operand is the row after it.
        Node::Nary {
            chr,
            sub,
            sup,
            body,
            pr,
        } => {
            let beside = value(pr, "limLoc") == Some("subSup")
                || (value(pr, "limLoc").is_none() && ('∫'..='∳').contains(chr));
            let tag = match (sub, sup, beside) {
                (Some(_), Some(_), true) => "msubsup",
                (Some(_), Some(_), false) => "munderover",
                (Some(_), None, true) => "msub",
                (Some(_), None, false) => "munder",
                (None, Some(_), true) => "msup",
                (None, Some(_), false) => "mover",
                (None, None, _) => "",
            };
            let op = format!("<mo largeop=\"true\">{chr}</mo>");
            if tag.is_empty() {
                s.push_str(&op);
            } else {
                let _ = write!(s, "<{tag}>{op}");
                for x in [sub, sup].into_iter().flatten() {
                    one(s, x, al);
                }
                let _ = write!(s, "</{tag}>");
            }
            one(s, body, al);
        }
        // §3.3.1 mrow with fences
        Node::Delim {
            open,
            close,
            parts,
            pr,
        } => {
            s.push_str("<mrow>");
            fence(s, *open, "prefix");
            let sep = value(pr, "sepChr").unwrap_or("|");
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    let _ = write!(s, "<mo separator=\"true\">{}</mo>", esc(sep));
                }
                one(s, p, al);
            }
            fence(s, *close, "postfix");
            s.push_str("</mrow>");
        }
        // §3.2.5.5: a function and its argument with U+2061 between them.
        Node::Func { name, arg, .. } => {
            one(s, name, al);
            s.push_str("<mo>\u{2061}</mo>");
            one(s, arg, al);
        }
        // §3.4.4 munder, §3.4.5 mover
        Node::Limit {
            base, lim, upper, ..
        } => wrap(s, if *upper { "mover" } else { "munder" }, &[base, lim], al),
        // §3.5.1 mtable
        Node::Matrix(rows, _) => table(s, "", rows.iter().map(Vec::as_slice), al),
        Node::EqArray(rows, _) => table(
            s,
            " columnalign=\"left\"",
            rows.iter().map(std::slice::from_ref),
            true,
        ),
        Node::Accent { chr, base, .. } => {
            s.push_str("<mover accent=\"true\">");
            one(s, base, al);
            let c = ACCENTS.iter().find(|a| a.0 == *chr).map_or(*chr, |a| a.1);
            let _ = write!(s, "<mo>{}</mo></mover>", esc(&c.to_string()));
        }
        Node::Bar { top, base, .. } => {
            let (tag, c) = if *top {
                ("mover", '‾')
            } else {
                ("munder", '_')
            };
            over_under(s, tag, base, c, al);
        }
        Node::GroupChr { base, pr } => {
            let c = value(pr, "chr").map_or(Some('⏟'), |v| v.chars().next());
            let tag = if value(pr, "pos") == Some("top") {
                "mover"
            } else {
                "munder"
            };
            match c {
                Some(c) => over_under(s, tag, base, c, al),
                None => one(s, base, al),
            }
        }
        Node::Boxed { base, .. } => one(s, base, al),
        // §3.3.9 menclose
        Node::BorderBox { base, pr } => {
            let sides = [
                ("hideTop", "top"),
                ("hideBot", "bottom"),
                ("hideLeft", "left"),
                ("hideRight", "right"),
            ];
            let strikes = [
                ("strikeH", "horizontalstrike"),
                ("strikeV", "verticalstrike"),
                ("strikeBLTR", "updiagonalstrike"),
                ("strikeTLBR", "downdiagonalstrike"),
            ];
            let mut parts: Vec<&str> = sides
                .iter()
                .filter(|(k, _)| !flag(pr, k, false))
                .map(|(_, v)| *v)
                .collect();
            if parts.len() == sides.len() {
                parts = vec!["box"];
            }
            parts.extend(
                strikes
                    .iter()
                    .filter(|(k, _)| flag(pr, k, false))
                    .map(|(_, v)| *v),
            );
            let tag = format!("menclose notation=\"{}\"", parts.join(" "));
            wrap(s, &tag, &[base], al);
        }
        // §3.3.7 mphantom
        Node::Phantom { base, pr } => {
            if flag(pr, "show", true) {
                one(s, base, al);
            } else {
                wrap(s, "mphantom", &[base], al);
            }
        }
        // §3.4.7 mmultiscripts
        Node::PreScripts { sub, sup, base, .. } => {
            s.push_str("<mmultiscripts>");
            one(s, base, al);
            s.push_str("<mprescripts/>");
            one(s, sub, al);
            one(s, sup, al);
            s.push_str("</mmultiscripts>");
        }
    }
}

fn over_under(s: &mut String, tag: &str, base: &[Node], c: char, al: bool) {
    let _ = write!(s, "<{tag}>");
    one(s, base, al);
    let _ = write!(
        s,
        "<mo stretchy=\"true\">{}</mo></{tag}>",
        esc(&c.to_string())
    );
}

// -------------------------------------------------------------------------------------- read

/// The Office Math zone of a MathML document (`None` when it is none or has nothing in it).
#[must_use]
pub fn from_mathml(xml: &[u8]) -> Option<String> {
    let root = bo_drawingml::dom::parse(xml, "content.xml").ok()?;
    if root.local() != "math" {
        return None;
    }
    if let Some(own) = annotated(&root) {
        return Some(own);
    }
    let kids: Vec<&XmlElement> = root.elements().collect();
    let nodes = crate::unicode_math::merge(read_row(&kids, 0));
    if nodes.is_empty() {
        return None;
    }
    let math = to_omml(&nodes);
    let ns = crate::omml::NS;
    let display = root.attr("display") == Some("block") || root.attr("mode") == Some("display");
    Some(if display {
        format!("<m:oMathPara xmlns:m=\"{ns}\">{math}</m:oMathPara>")
    } else {
        math.replacen("<m:oMath>", &format!("<m:oMath xmlns:m=\"{ns}\">"), 1)
    })
}

/// The zone kept in the annotation, when the presentation is what it gives.
fn annotated(root: &XmlElement) -> Option<String> {
    let note = root
        .elements()
        .find(|e| e.local() == "semantics")?
        .elements()
        .find(|e| e.local() == "annotation" && e.attr("encoding") == Some(OMML))?;
    let xml = note.text();
    let el = bo_drawingml::dom::parse(xml.as_bytes(), "/word/document.xml").ok()?;
    let zone = matches!(el.name.as_str(), "m:oMath" | "m:oMathPara");
    if !zone || !plain(&el, false) {
        return None;
    }
    let again = to_mathml(&xml)?;
    let again = bo_drawingml::dom::parse(again.as_bytes(), "content.xml").ok()?;
    (again == *root).then_some(xml)
}

/// Only math markup and run properties: nothing that names another part or another namespace.
fn plain(el: &XmlElement, in_rpr: bool) -> bool {
    let rpr = in_rpr || el.name == "w:rPr";
    let known = el.name.starts_with("m:") || (rpr && el.name.starts_with("w:"));
    known
        && el.attrs.iter().all(|(k, _)| {
            ["m:", "w:", "xml:", "xmlns:m", "xmlns:w"]
                .iter()
                .any(|p| k.starts_with(p))
        })
        && el.elements().all(|e| plain(e, rpr))
}

/// The text of a token element (§2.1.7: white space at its ends goes, inside it is one space).
fn token(el: &XmlElement) -> String {
    let t = el.text();
    let words: Vec<&str> = t
        .split(|c: char| c.is_ascii_whitespace())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").replace('\u{A0}', " ")
}

/// The one character of an operator, through rows of one element.
fn operator(el: &XmlElement) -> Option<char> {
    let mut el = el;
    for _ in 0..MAX_DEPTH {
        if el.local() == "mo" {
            let t = token(el);
            let mut c = t.chars();
            return c.next().filter(|_| c.next().is_none());
        }
        let mut kids = el.elements();
        match (el.local(), kids.next(), kids.next()) {
            ("mrow" | "mstyle", Some(k), None) => el = k,
            _ => return None,
        }
    }
    None
}

/// A node with its property elements, marked as read so that they are kept.
fn with(mut n: Node, kids: &[(&str, &str)]) -> Node {
    let read = sigs(&node_managed(&n));
    if let Some(pr) = n.pr_mut() {
        pr.kids = props(kids);
        pr.read = Some(read);
    }
    n
}

fn props(kids: &[(&str, &str)]) -> Vec<XmlElement> {
    kids.iter()
        .map(|(k, v)| {
            let mut e = XmlElement::new(&format!("m:{k}"));
            e.attrs.push(("m:val".into(), (*v).into()));
            e
        })
        .collect()
}

/// A letter run with the `mathvariant` (§3.2.2) of its element.
fn letters(t: String, variant: Option<&str>, digits: bool) -> Node {
    let single = t.chars().count() == 1;
    let (scr, sty) = match variant {
        Some("normal") => ("", "p"),
        Some("bold") => ("", "b"),
        Some("bold-italic") => ("", "bi"),
        Some("double-struck") => ("double-struck", ""),
        Some("script") => ("script", ""),
        Some("bold-script") => ("script", "b"),
        Some("fraktur") => ("fraktur", ""),
        Some("bold-fraktur") => ("fraktur", "b"),
        Some("sans-serif") => ("sans-serif", "p"),
        Some("bold-sans-serif") => ("sans-serif", "b"),
        Some("sans-serif-italic") => ("sans-serif", ""),
        Some("sans-serif-bold-italic") => ("sans-serif", "bi"),
        Some("monospace") => ("monospace", ""),
        Some("italic") => ("", ""),
        // §3.2.3: an identifier of one letter is italic, a longer one upright.
        _ if single || digits => ("", ""),
        _ => ("", "p"),
    };
    let style = if sty == "p" {
        Style::Upright
    } else {
        Style::Math
    };
    let kids: Vec<(&str, &str)> = [("scr", scr), ("sty", sty)]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let read = (!kids.is_empty()).then(|| sigs(&run_managed(style)));
    let math = Pr {
        kids: props(&kids),
        read,
    };
    Node::Run(t, style, RunPr { math, text: None })
}

/// Does an operand of a large operator end before this operator?
fn ends_operand(el: &XmlElement) -> bool {
    operator(el).is_some_and(|c| "=<>≤≥≠≈≡≅∼∝→⇒⇔+-−±∓,;".contains(c))
}

fn read_row(els: &[&XmlElement], depth: usize) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    if depth > MAX_DEPTH {
        return out;
    }
    // Where the nodes of the element before begin: the name of a function.
    let mut before = 0;
    let mut i = 0;
    while let Some(el) = els.get(i) {
        i += 1;
        if operator(el) == Some('\u{2061}') {
            let name = out.split_off(before.min(out.len()));
            let arg = els.get(i).map(|e| read(e, depth + 1)).unwrap_or_default();
            i += 1;
            out.push(Node::Func {
                name,
                arg,
                pr: Pr::default(),
            });
            continue;
        }
        before = out.len();
        if let Some((chr, sub, sup, beside)) = large(el, depth) {
            // The row after it, or all up to the next relation or sum.
            let n = match els.get(i) {
                Some(e) if e.local() == "mrow" => 1,
                _ => els[i..].iter().take_while(|e| !ends_operand(e)).count(),
            };
            let body = read_row(&els[i..i + n], depth + 1);
            i += n;
            let mut kids = vec![
                ("chr", chr.to_string()),
                ("limLoc", if beside { "subSup" } else { "undOvr" }.into()),
            ];
            for (k, x) in [("subHide", &sub), ("supHide", &sup)] {
                if x.is_none() {
                    kids.push((k, "1".into()));
                }
            }
            let kids: Vec<(&str, &str)> = kids.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let node = Node::Nary {
                chr,
                sub,
                sup,
                body,
                pr: Pr::default(),
            };
            out.push(with(node, &kids));
            continue;
        }
        out.extend(read(el, depth + 1));
    }
    out
}

type Large = (char, Option<Vec<Node>>, Option<Vec<Node>>, bool);

/// A large operator with its limits: the operator, below, above, and whether they stand beside it.
fn large(el: &XmlElement, depth: usize) -> Option<Large> {
    let nary = |e: &XmlElement| operator(e).filter(|c| NARY.contains(*c));
    if let Some(c) = nary(el) {
        return Some((c, None, None, true));
    }
    let kids: Vec<&XmlElement> = el.elements().collect();
    let c = nary(kids.first()?)?;
    let arg = |i: usize| kids.get(i).map(|e| read(e, depth + 1));
    Some(match el.local() {
        "msub" => (c, arg(1), None, true),
        "msup" => (c, None, arg(1), true),
        "msubsup" => (c, arg(1), arg(2), true),
        "munder" => (c, arg(1), None, false),
        "mover" => (c, None, arg(1), false),
        "munderover" => (c, arg(1), arg(2), false),
        _ => return None,
    })
}

/// A row whose first element opens and whose last one closes: a delimiter structure.
fn fenced(kids: &[&XmlElement], depth: usize) -> Option<Node> {
    let grows = |e: &XmlElement| {
        e.local() == "mo" && e.attr("stretchy") != Some("false") && e.attr("separator").is_none()
    };
    let at = |e: Option<&&XmlElement>, set: &str| {
        e.filter(|e| grows(e))
            .and_then(|e| operator(e))
            .filter(|c| set.contains(*c))
    };
    let opens = "([{⟨⌊⌈⟦|‖∣∥";
    let closes = ")]}⟩⌋⌉⟧|‖∣∥";
    let open = at(kids.first(), opens)?;
    let close = at(kids.last(), closes).filter(|_| kids.len() > 1);
    let inner = &kids[1..kids.len() - usize::from(close.is_some())];
    // Another fence of the row's own level: these two may not belong together.
    if inner
        .iter()
        .any(|e| at(Some(e), opens).is_some() || at(Some(e), closes).is_some())
    {
        return None;
    }
    let is_sep = |e: &&XmlElement| e.local() == "mo" && e.attr("separator") == Some("true");
    let sep = inner.iter().copied().find(|e| is_sep(e)).map(token);
    let parts = inner
        .split(|e| is_sep(e))
        .map(|p| read_row(p, depth + 1))
        .collect();
    Some(delimited(Some(open), close, sep.as_deref(), parts))
}

fn delimited(
    open: Option<char>,
    close: Option<char>,
    sep: Option<&str>,
    parts: Vec<Vec<Node>>,
) -> Node {
    let text = |c: Option<char>| c.map(String::from).unwrap_or_default();
    let (b, e) = (text(open), text(close));
    let mut kids = vec![("begChr", b.as_str())];
    kids.extend(sep.filter(|s| *s != "|").map(|s| ("sepChr", s)));
    kids.push(("endChr", &e));
    let node = Node::Delim {
        open,
        close,
        parts,
        pr: Pr::default(),
    };
    with(node, &kids)
}

/// What stands over or under a base: an accent, a bar, a brace or a limit.
fn attached(base: Vec<Node>, mark: &XmlElement, top: bool, depth: usize) -> Node {
    let pr = Pr::default();
    match operator(mark) {
        Some('‾' | '¯' | '―' | '\u{305}' | '\u{304}') if top => Node::Bar { top, base, pr },
        Some('_' | '\u{332}' | '‾' | '¯') if !top => Node::Bar { top, base, pr },
        Some(c) if "⏞⏟⏜⏝⎴⎵".contains(c) => {
            let c = c.to_string();
            let (pos, jc) = if top { ("top", "bot") } else { ("bot", "top") };
            with(
                Node::GroupChr { base, pr },
                &[("chr", &c), ("pos", pos), ("vertJc", jc)],
            )
        }
        Some(c) if top && ACCENTS.iter().any(|a| a.0 == c || a.1 == c) => {
            let chr = ACCENTS.iter().find(|a| a.1 == c).map_or(c, |a| a.0);
            Node::Accent { chr, base, pr }
        }
        _ => Node::Limit {
            base,
            lim: read(mark, depth + 1),
            upper: top,
            pr,
        },
    }
}

fn read(el: &XmlElement, depth: usize) -> Vec<Node> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let kids: Vec<&XmlElement> = el.elements().collect();
    let arg = |i: usize| kids.get(i).map(|e| read(e, depth + 1)).unwrap_or_default();
    // §3.1.3.1: several arguments of these are one row.
    let all = || read_row(&kids, depth + 1);
    let pr = Pr::default();
    let node = match el.local() {
        "mi" | "mn" => {
            let t = token(el);
            if t.is_empty() {
                return Vec::new();
            }
            letters(t, el.attr("mathvariant"), el.local() == "mn")
        }
        "mo" => {
            let t = token(el);
            // §3.2.5.5: invisible function application, times, separator and plus.
            if t.is_empty() || t.chars().all(|c| ('\u{2061}'..='\u{2064}').contains(&c)) {
                return Vec::new();
            }
            Node::run(if t == "-" { "−".into() } else { t }, Style::Math)
        }
        "mtext" | "ms" => {
            let t = token(el);
            if t.is_empty() {
                return Vec::new();
            }
            let blank = t.trim().is_empty();
            Node::run(t, if blank { Style::Math } else { Style::Normal })
        }
        "mspace" => {
            let w = el.attr("width").unwrap_or("0");
            if w.starts_with(['0', '-']) && !w.starts_with("0.") {
                return Vec::new();
            }
            Node::run(" ", Style::Math)
        }
        "mfrac" => {
            let (num, den) = (arg(0), arg(1));
            let thin = el
                .attr("linethickness")
                .is_some_and(|t| t.trim_end_matches(|c: char| c.is_alphabetic()).trim() == "0");
            let node = Node::Frac {
                num,
                den,
                bar: !thin,
                pr,
            };
            if el.attr("bevelled") == Some("true") {
                with(node, &[("type", "skw")])
            } else {
                node
            }
        }
        "msqrt" => Node::Rad {
            deg: None,
            body: all(),
            pr,
        },
        "mroot" => Node::Rad {
            deg: Some(arg(1)),
            body: arg(0),
            pr,
        },
        "msub" | "msup" | "msubsup" => Node::Scripts {
            base: arg(0),
            sub: (el.local() != "msup").then(|| arg(1)),
            sup: match el.local() {
                "msup" => Some(arg(1)),
                "msubsup" => Some(arg(2)),
                _ => None,
            },
            pr,
        },
        "munder" | "mover" | "munderover" => {
            let mut base = arg(0);
            let marks = kids.iter().skip(1).take(2).enumerate();
            for (i, m) in marks {
                let top = i == 1 || el.local() == "mover";
                base = vec![attached(base, m, top, depth)];
            }
            return base;
        }
        "mmultiscripts" => {
            let split = kids.iter().position(|e| e.local() == "mprescripts");
            let after = kids.get(1..split.unwrap_or(kids.len())).unwrap_or_default();
            let pre = split.map_or(&[][..], |i| &kids[i + 1..]);
            let mut base = arg(0);
            let script = |e: Option<&&XmlElement>| {
                e.filter(|e| e.local() != "none")
                    .map(|e| read(e, depth + 1))
                    .filter(|n| !n.is_empty())
            };
            for pair in after.chunks(2) {
                let (sub, sup) = (script(pair.first()), script(pair.get(1)));
                if sub.is_some() || sup.is_some() {
                    base = vec![Node::Scripts {
                        base,
                        sub,
                        sup,
                        pr: Pr::default(),
                    }];
                }
            }
            for pair in pre.chunks(2) {
                base = vec![Node::PreScripts {
                    sub: script(pair.first()).unwrap_or_default(),
                    sup: script(pair.get(1)).unwrap_or_default(),
                    base,
                    pr: Pr::default(),
                }];
            }
            return base;
        }
        "mtable" => {
            let rows: Vec<Vec<Vec<Node>>> = kids
                .iter()
                .map(|r| {
                    let skip = usize::from(r.local() == "mlabeledtr");
                    r.elements()
                        .skip(skip)
                        .map(|c| read_row(&c.elements().collect::<Vec<_>>(), depth + 1))
                        .collect()
                })
                .collect();
            let single = rows.iter().all(|r| r.len() == 1);
            if single
                && el
                    .attr("columnalign")
                    .is_some_and(|a| a.starts_with("left"))
            {
                Node::EqArray(rows.into_iter().flatten().collect(), pr)
            } else {
                Node::Matrix(rows, pr)
            }
        }
        // §3.3.8 mfenced
        "mfenced" => {
            let c = |k: &str, d: &str| el.attr(k).unwrap_or(d).trim().chars().next();
            let sep = el.attr("separators").unwrap_or(",").trim();
            let sep: String = sep.chars().take(1).collect();
            let parts = kids.iter().map(|e| read(e, depth + 1)).collect();
            delimited(c("open", "("), c("close", ")"), Some(&sep), parts)
        }
        "menclose" => {
            let base = all();
            let parts = el.attr("notation").unwrap_or("longdiv");
            let has = |n: &str| parts.split_whitespace().any(|p| p == n);
            if has("radical") {
                Node::Rad {
                    deg: None,
                    body: base,
                    pr,
                }
            } else {
                let framed = has("box") || has("roundedbox") || has("circle");
                let mut on = Vec::new();
                for (k, n) in [
                    ("hideTop", "top"),
                    ("hideBot", "bottom"),
                    ("hideLeft", "left"),
                    ("hideRight", "right"),
                ] {
                    if !framed && !has(n) {
                        on.push((k, "1"));
                    }
                }
                for (k, n) in [
                    ("strikeH", "horizontalstrike"),
                    ("strikeV", "verticalstrike"),
                    ("strikeBLTR", "updiagonalstrike"),
                    ("strikeTLBR", "downdiagonalstrike"),
                ] {
                    if has(n) {
                        on.push((k, "1"));
                    }
                }
                if on.len() == 4 && on.iter().all(|(k, _)| k.starts_with("hide")) {
                    // A notation Office Math has no form for: what it encloses.
                    return base;
                }
                with(Node::BorderBox { base, pr }, &on)
            }
        }
        "mphantom" => with(Node::Phantom { base: all(), pr }, &[("show", "0")]),
        "mrow" => match fenced(&kids, depth) {
            Some(d) => d,
            None => return all(),
        },
        // §5.1 semantics, §3.7.1 maction: the first child is what shows.
        "semantics" | "maction" => return arg(0),
        "annotation" | "annotation-xml" | "mprescripts" | "none" | "mglyph" => return Vec::new(),
        // mstyle, mpadded, merror and what is not known: its content.
        _ if kids.is_empty() => match el.children.first() {
            Some(XmlNode::Text(t)) if !t.trim().is_empty() => {
                Node::run(t.trim().to_owned(), Style::Normal)
            }
            _ => return Vec::new(),
        },
        _ => return all(),
    };
    vec![node]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(linear: &str) -> String {
        to_omml(&crate::unicode_math::parse(linear))
    }

    /// The presentation alone, as an application that knows no annotation leaves it.
    fn without_annotation(x: &str) -> String {
        let (a, rest) = x.split_once("<annotation").unwrap_or((x, ""));
        let rest = rest.split_once("</annotation>").map_or("", |r| r.1);
        format!("{a}{rest}")
    }

    #[test]
    fn structures_become_mathml_and_come_back() {
        for (linear, part) in [
            (
                "a/b",
                "<mfrac><mrow><mi>a</mi></mrow><mrow><mi>b</mi></mrow></mfrac>",
            ),
            (
                "x^2",
                "<msup><mrow><mi>x</mi></mrow><mrow><mn>2</mn></mrow></msup>",
            ),
            ("x_i^2", "<msubsup>"),
            ("√(x+1)", "<msqrt>"),
            ("∑_(i=0)^n▒i", "<munderover><mo largeop=\"true\">∑</mo>"),
            ("∫_0^1▒x", "<msubsup><mo largeop=\"true\">∫</mo>"),
            (
                "(a/b)",
                "<mo fence=\"true\" form=\"prefix\" stretchy=\"true\">(</mo>",
            ),
            ("sin⁡x", "<mo>\u{2061}</mo>"),
            (
                "(■(a&b@c&d))",
                "<mtable><mtr><mtd><mi>a</mi></mtd><mtd><mi>b</mi></mtd></mtr>",
            ),
        ] {
            let omml = zone(linear);
            let m = to_mathml(&omml).unwrap();
            assert!(m.contains(part), "{linear}: {m}");
            assert_eq!(from_mathml(m.as_bytes()).as_deref(), Some(&*omml));
            // Without the annotation the structure is the same.
            let read = from_mathml(without_annotation(&m).as_bytes()).unwrap();
            let shape = |x: &str| {
                let x = to_mathml(x).unwrap();
                without_annotation(&x)
            };
            assert_eq!(shape(&read), shape(&omml), "{linear}");
        }
    }

    #[test]
    fn an_equation_edited_elsewhere_is_not_the_one_of_the_annotation() {
        let m = to_mathml(&zone("x+1")).unwrap();
        let edited = m.replace("<mn>1</mn>", "<mn>2</mn>");
        let read = from_mathml(edited.as_bytes()).unwrap();
        assert!(read.contains('2') && !read.contains('1'), "{read}");
    }

    #[test]
    fn an_annotation_with_other_markup_is_left_out() {
        let bad = zone("x").replace(
            "</m:oMath>",
            "<w:object><v:imagedata r:id=\"rId9\"/></w:object></m:oMath>",
        );
        let m = to_mathml(&bad).unwrap();
        let read = from_mathml(m.as_bytes()).unwrap();
        assert!(!read.contains("rId9") && read.contains('x'), "{read}");
    }

    #[test]
    fn mathml_of_other_applications_is_read() {
        let doc = |x: &str| format!("<m:math xmlns:m=\"{NS}\" display=\"block\">{x}</m:math>");
        let read = |x: &str| from_mathml(doc(x).as_bytes()).unwrap();
        let x = read("<m:mfenced><m:mi>a</m:mi><m:mi>b</m:mi></m:mfenced>");
        assert!(x.starts_with("<m:oMathPara "), "{x}");
        assert!(x.contains(r#"<m:sepChr m:val=","/>"#), "{x}");
        let x = read("<m:mover><m:mi>x</m:mi><m:mo>¯</m:mo></m:mover>");
        assert!(x.contains(r#"<m:pos m:val="top"/>"#), "{x}");
        // The operand of a sum ends before the next relation.
        let x = read(
            "<m:munder><m:mo>∑</m:mo><m:mi>i</m:mi></m:munder><m:mi>a</m:mi><m:mo>=</m:mo><m:mn>1</m:mn>",
        );
        assert!(x.contains("</m:nary><m:r>"), "{x}");
        assert!(from_mathml(b"<svg/>").is_none());
        assert!(from_mathml(doc("").as_bytes()).is_none());
    }

    #[test]
    fn deep_nesting_ends() {
        let x = format!(
            "<math>{}<mi>x</mi>{}</math>",
            "<mrow>".repeat(240),
            "</mrow>".repeat(240)
        );
        let _ = from_mathml(x.as_bytes());
    }

    #[test]
    fn a_fraction_needs_more_height_than_a_letter() {
        let (w, h) = extent(&zone("a/b"));
        assert!(w > 0.4 && h > 2.0, "{w} {h}");
        assert!(extent(&zone("x")).1 < 2.0);
    }
}
