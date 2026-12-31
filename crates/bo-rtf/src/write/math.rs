//! Equations: the elements of Office Math (ECMA-376 Part 1, §22.1) are control words with an `m`
//! before their name, their `m:val` is the text of the group.

use super::{escape, Writer};
use bo_model::slide::{XmlElement, XmlNode};
use bo_model::{Color, HalfPoints, RunProps};
use std::fmt::Write as _;

/// Objects: readers want the group of properties also where it is empty.
const OBJECTS: &[&str] = &[
    "acc",
    "bar",
    "borderBox",
    "box",
    "d",
    "eqArr",
    "f",
    "func",
    "groupChr",
    "limLow",
    "limUpp",
    "m",
    "nary",
    "phant",
    "rad",
    "sPre",
    "sSub",
    "sSubSup",
    "sSup",
];

/// §22.9.2.7 ST_OnOff: without a value they are on.
const SWITCHES: &[&str] = &[
    "aln",
    "alnScr",
    "degHide",
    "diff",
    "grow",
    "hideBot",
    "hideLeft",
    "hideRight",
    "hideTop",
    "maxDist",
    "noBreak",
    "objDist",
    "opEmu",
    "plcHide",
    "show",
    "strikeBLTR",
    "strikeH",
    "strikeTLBR",
    "strikeV",
    "subHide",
    "supHide",
    "transp",
    "zeroAsc",
    "zeroDesc",
    "zeroWid",
];

/// Elements in elements that are written.
const MAX_DEPTH: usize = 100;

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn elements(e: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    e.children.iter().filter_map(|c| match c {
        XmlNode::Element(e) => Some(e),
        XmlNode::Text(_) => None,
    })
}

fn child<'a>(e: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    elements(e).find(|c| local(&c.name) == name)
}

fn value(e: &XmlElement) -> Option<&str> {
    (e.attrs.iter())
        .find(|(n, _)| local(n) == "val")
        .map(|(_, v)| v.as_str())
}

/// The element is Office Math: its prefix is that of the equation.
fn is_math(e: &XmlElement, prefix: &str) -> bool {
    e.name.split_once(':').map_or("", |(p, _)| p) == prefix
}

/// `look` with what the `w:rPr` of `e` says of its own.
fn look_of(e: &XmlElement, look: &RunProps, prefix: &str) -> RunProps {
    let mut out = look.clone();
    let Some(props) = elements(e).find(|c| local(&c.name) == "rPr" && !is_math(c, prefix)) else {
        return out;
    };
    let hex = |v: &str| {
        let n = u32::from_str_radix(v, 16).ok().filter(|_| v.len() == 6)?;
        let [_, r, g, b] = n.to_be_bytes();
        Some(Color { r, g, b })
    };
    if let Some(c) = child(props, "color").and_then(value).and_then(hex) {
        out.color = Some(c);
    }
    if let Some(n) = (child(props, "sz").and_then(value)).and_then(|v| v.parse().ok()) {
        out.size = Some(HalfPoints(n));
    }
    out
}

impl Writer<'_> {
    /// The equation `e` (§22.1.2.77 oMath or §22.1.2.78 oMathPara); `text` for readers that know
    /// none.
    pub(super) fn math(&mut self, e: &XmlElement, look: &RunProps, text: &str) {
        let prefix = e.name.split_once(':').map_or("", |(p, _)| p);
        let look = RunProps {
            font: Some("Cambria Math".into()),
            bold: None,
            italic: None,
            ..look.clone()
        };
        self.out.push_str("{\\mmath");
        self.math_element(e, &look, prefix, 0);
        self.out.push_str("{\\mmathPict ");
        escape(text, &mut self.out);
        self.out.push_str("}}");
    }

    fn math_element(&mut self, e: &XmlElement, look: &RunProps, prefix: &str, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let name = local(&e.name);
        if !is_math(e, prefix) {
            // What is inserted is there, what is deleted is not (§17.13.5).
            if matches!(name, "ins" | "moveTo" | "smartTag") {
                for c in elements(e) {
                    self.math_element(c, look, prefix, depth + 1);
                }
            }
            return;
        }
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            return;
        }
        match name {
            "r" => return self.math_run(e, look, prefix),
            "ctrlPr" => return self.math_look(&look_of(e, look, prefix)),
            // §22.1.3.5 ST_Jc by its number, without a group: a word would be read as text.
            "jc" => {
                let side = match value(e) {
                    Some("center") => 2,
                    Some("left") => 3,
                    Some("right") => 4,
                    _ => 1,
                };
                return self.put("mjc", side);
            }
            _ => {}
        }
        self.out.push_str(if matches!(name, "oMath" | "oMathPara") {
            "{\\*\\m"
        } else {
            "{\\m"
        });
        self.out.push_str(name);
        let props = format!("{name}Pr");
        if OBJECTS.contains(&name) && child(e, &props).is_none() {
            let _ = write!(self.out, "{{\\m{props}");
            self.math_look(look);
            self.out.push('}');
        }
        let object = name.strip_suffix("Pr").filter(|n| OBJECTS.contains(n));
        if object.is_some() {
            match child(e, "ctrlPr") {
                Some(c) => self.math_look(&look_of(c, look, prefix)),
                None => self.math_look(look),
            }
        }
        if e.children.is_empty() {
            let v = value(e).unwrap_or_default();
            let v = match v {
                "" | "1" | "true" | "on" if SWITCHES.contains(&name) => "on",
                "0" | "false" | "off" if SWITCHES.contains(&name) => "off",
                v => v,
            };
            self.out.push(' ');
            escape(v, &mut self.out);
        }
        for c in elements(e).filter(|c| object.is_none() || local(&c.name) != "ctrlPr") {
            self.math_element(c, look, prefix, depth + 1);
        }
        self.out.push('}');
    }

    /// §22.1.2.23 ctrlPr: the look of the lines and signs of an object.
    fn math_look(&mut self, look: &RunProps) {
        self.out.push_str("{\\mctrlPr");
        self.char_props(look);
        self.out.push('}');
    }

    /// §22.1.2.87 r.
    fn math_run(&mut self, e: &XmlElement, look: &RunProps, prefix: &str) {
        let props = elements(e).find(|c| local(&c.name) == "rPr" && is_math(c, prefix));
        let of = |name| props.and_then(|p| child(p, name));
        self.out.push_str("{\\mr");
        if of("lit").is_some_and(|x| !matches!(value(x), Some("0" | "false" | "off"))) {
            self.out.push_str("\\mlit");
        }
        if of("nor").is_some_and(|x| !matches!(value(x), Some("0" | "false" | "off"))) {
            self.out.push_str("\\mnor");
        } else {
            // §22.1.3.7 ST_Script and §22.1.3.10 ST_Style by their number.
            let script = match of("scr").and_then(value) {
                Some("script") => 1,
                Some("fraktur") => 2,
                Some("double-struck") => 3,
                Some("sans-serif") => 4,
                Some("monospace") => 5,
                _ => 0,
            };
            let style = match of("sty").and_then(value) {
                Some("p") => 0,
                Some("b") => 1,
                Some("bi") => 3,
                _ => 2,
            };
            self.put("mscr", script);
            self.put("msty", style);
        }
        self.char_props(&look_of(e, look, prefix));
        self.out.push(' ');
        for t in elements(e).filter(|c| local(&c.name) == "t") {
            for c in &t.children {
                if let XmlNode::Text(t) = c {
                    escape(t, &mut self.out);
                }
            }
        }
        self.out.push('}');
    }
}
