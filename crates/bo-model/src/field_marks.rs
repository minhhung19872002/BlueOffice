//! The parts of complex fields (ECMA-376 Part 1, §17.16.18 fldChar, §17.16.23 instrText) in the
//! text, for writers of formats that have them as groups.

use crate::write::{Block, RunContent};

/// Complex-field structure marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldMark {
    /// The field starts, its code follows.
    Begin,
    /// The code ends, the result follows.
    Separate,
    /// The field ends.
    End,
    /// A part of the code.
    Instr(String),
}

/// Text of an XML part.
pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The field mark `c` is.
pub fn mark_of(c: &RunContent) -> Option<FieldMark> {
    let RunContent::Opaque(raw) = c else {
        return None;
    };
    let x = &raw.xml;
    if x.contains("fldChar") {
        let has = |k: &str| x.contains(&format!("\"{k}\"")) || x.contains(&format!("'{k}'"));
        if has("begin") {
            Some(FieldMark::Begin)
        } else if has("separate") {
            Some(FieldMark::Separate)
        } else if has("end") {
            Some(FieldMark::End)
        } else {
            None
        }
    } else if x.contains("instrText") {
        let gt = x.find('>')?;
        let rest = &x[gt + 1..];
        if x[..gt].ends_with('/') {
            return Some(FieldMark::Instr(String::new()));
        }
        let end = rest.rfind("</").unwrap_or(rest.len());
        Some(FieldMark::Instr(unescape(&rest[..end])))
    } else {
        None
    }
}

/// What a mark does in a text whose fields are all whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldStep {
    /// A field starts with its code.
    Open,
    /// A part of the code.
    Code(String),
    /// The code ends, the result follows.
    Result,
    /// The field ends.
    Close {
        /// It has a result.
        result: bool,
        /// It started in another paragraph.
        across: bool,
    },
    /// Part of a field that is not all here.
    Nothing,
}

/// The step of every field mark in the paragraphs of `blocks`, in their order. The text of a
/// table cell is a text of its own.
pub fn field_steps(blocks: &[Block]) -> Vec<FieldStep> {
    struct Open {
        paragraph: usize,
        begin: usize,
        code: Vec<(usize, String)>,
        separate: Option<usize>,
    }
    let mut steps = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    for (paragraph, b) in blocks.iter().enumerate() {
        let Block::Paragraph(p) = b else { continue };
        for mark in p.runs.iter().flat_map(|r| &r.content).filter_map(mark_of) {
            let at = steps.len();
            steps.push(FieldStep::Nothing);
            match mark {
                FieldMark::Begin => open.push(Open {
                    paragraph,
                    begin: at,
                    code: Vec::new(),
                    separate: None,
                }),
                FieldMark::Instr(t) => {
                    if let Some(f) = open.last_mut().filter(|f| f.separate.is_none()) {
                        f.code.push((at, t));
                    }
                }
                FieldMark::Separate => {
                    if let Some(f) = open.last_mut() {
                        f.separate = f.separate.or(Some(at));
                    }
                }
                FieldMark::End => {
                    let Some(f) = open.pop() else { continue };
                    steps[f.begin] = FieldStep::Open;
                    for (i, t) in f.code {
                        steps[i] = FieldStep::Code(t);
                    }
                    if let Some(i) = f.separate {
                        steps[i] = FieldStep::Result;
                    }
                    steps[at] = FieldStep::Close {
                        result: f.separate.is_some(),
                        across: f.paragraph != paragraph,
                    };
                }
            }
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::{Paragraph, Raw, Run};

    #[test]
    fn only_whole_fields_have_steps() {
        let raw = |x: &str| Run {
            content: vec![RunContent::Opaque(Raw::new(x, 0))],
            ..Run::default()
        };
        let para = |runs| {
            Block::Paragraph(Paragraph {
                runs,
                ..Paragraph::default()
            })
        };
        let begin = "<w:fldChar w:fldCharType=\"begin\"/>";
        let separate = "<w:fldChar w:fldCharType=\"separate\"/>";
        let end = "<w:fldChar w:fldCharType=\"end\"/>";
        let code = "<w:instrText xml:space=\"preserve\"> TOC &amp; </w:instrText>";
        let blocks = [
            para(vec![raw(end), raw(begin), raw(begin), raw(code)]),
            para(vec![raw(separate), raw(end)]),
        ];
        let close = FieldStep::Close {
            result: true,
            across: true,
        };
        let want = [
            FieldStep::Nothing,
            FieldStep::Nothing,
            FieldStep::Open,
            FieldStep::Code(" TOC & ".into()),
            FieldStep::Result,
            close,
        ];
        assert_eq!(field_steps(&blocks), want);
    }
}
