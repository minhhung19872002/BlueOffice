//! Tables of contents: a TOC field over whole paragraphs (ECMA-376 Part 1, §17.16.5.68) is a
//! `text:table-of-content` (ODF 1.3 Part 3, §8.3). Other applications have a table they can
//! update only from that element; between field marks they show its text.

use crate::dom::{escape, Element};
use crate::ns::{BO, TEXT};
use crate::odt_fields as fields;
use bo_model::{Block, Paragraph, Run, RunContent, RunProps};

/// A table of contents at the start of some blocks.
pub(crate) struct Toc {
    /// The code of the field.
    pub code: String,
    /// Index of its last paragraph.
    pub last: usize,
    /// The paragraphs that held its marks, without them, by index.
    pub bare: Vec<(usize, Block)>,
}

/// Content that shows nothing: marks of bookmarks, controls and fields.
fn hidden(c: &RunContent) -> bool {
    match c {
        RunContent::Text(t) => t.is_empty(),
        RunContent::Markup(m) => !bo_model::index::is_math_xml(&m.xml),
        RunContent::ControlStart(_) | RunContent::ControlEnd(_) => true,
        _ => fields::fld_char(c).is_some(),
    }
}

/// `p` without the items `from..=to`, counted over all its runs.
fn without(p: &Paragraph, from: usize, to: usize) -> Block {
    let mut p = p.clone();
    let mut n = 0;
    for r in &mut p.runs {
        r.content.retain(|_| {
            n += 1;
            !(from..=to).contains(&(n - 1))
        });
    }
    p.runs.retain(|r| !r.content.is_empty());
    Block::Paragraph(p)
}

/// The switches of a code that this element can stand for: headings and outline levels. Lists
/// of figures (`\c`, `\a`) and of marked entries (`\f`) are other tables.
fn is_contents(code: &str) -> bool {
    let mut words = code.split_whitespace();
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("TOC"))
        && !words.any(|w| matches!(w.to_ascii_lowercase().as_str(), "\\c" | "\\a" | "\\f"))
}

/// The table of contents whose field begins in `blocks[at]`, when it covers whole paragraphs.
pub(crate) fn find(blocks: &[Block], at: usize) -> Option<Toc> {
    let items = |p: &Paragraph| -> Option<Vec<RunContent>> {
        // Tracked deletions leave their marks out: such a field stays between marks.
        (p.props.frame.is_none() && p.runs.iter().all(|r| r.props.del.is_none()))
            .then(|| p.runs.iter().flat_map(|r| r.content.clone()).collect())
    };
    let Block::Paragraph(first) = blocks.get(at)? else {
        return None;
    };
    let is_begin = |c: &RunContent| fields::fld_char(c) == Some("begin");
    first
        .runs
        .iter()
        .flat_map(|r| &r.content)
        .find(|c| is_begin(c))?;
    let content = items(first)?;
    let begin = content.iter().position(is_begin)?;
    let code = fields::code_of(content[begin + 1..].iter());
    if !content[..begin].iter().all(hidden) || !is_contents(&code) {
        return None;
    }
    let mut depth = 0usize;
    let mut separate = None;
    for (bi, b) in blocks.iter().enumerate().skip(at) {
        let Block::Paragraph(p) = b else {
            return None;
        };
        let content = if bi == at { content.clone() } else { items(p)? };
        let from = if bi == at { begin } else { 0 };
        for (i, c) in content.iter().enumerate().skip(from) {
            match fields::fld_char(c) {
                Some("begin") => depth += 1,
                Some("separate") if depth == 1 => separate = Some(i),
                Some("end") => depth = depth.saturating_sub(1),
                _ => continue,
            }
            if depth > 0 {
                continue;
            }
            // The end: alone in a paragraph after the table, or behind its last entry.
            let separate = separate?;
            let before = !content[..i].iter().all(hidden);
            let after = !content[i + 1..].iter().all(hidden);
            if after && (before || bi == at) {
                return None;
            }
            if bi == at {
                let Block::Paragraph(open) = without(p, i, i) else {
                    return None;
                };
                return Some(Toc {
                    code,
                    last: at,
                    bare: vec![(at, without(&open, begin, separate))],
                });
            }
            return Some(Toc {
                code,
                last: if before { bi } else { bi - 1 },
                bare: vec![
                    (at, without(first, begin, separate)),
                    (bi, without(p, i, i)),
                ],
            });
        }
        // The code ends where it began.
        separate?;
    }
    None
}

/// The last heading level of `\o "1-3"` (all nine without the switch).
fn levels(code: &str) -> u8 {
    let range = code.split_once("\\o").map_or("", |(_, r)| r.trim_start());
    let range = range.strip_prefix('"').unwrap_or(range);
    let end = range.split(['"', '\\']).next().unwrap_or("");
    end.rsplit('-')
        .next()
        .and_then(|n| n.trim().parse().ok())
        .filter(|n| (1..=9).contains(n))
        .unwrap_or(9)
}

/// Everything of the element before its paragraphs. `style`: the style of the entries of a level.
pub(crate) fn open(code: &str, n: usize, style: impl Fn(u8) -> String) -> String {
    let last = levels(code);
    let has = |s: &str| code.split_whitespace().any(|w| w.eq_ignore_ascii_case(s));
    // §8.3.1 text:table-of-content, §8.3.2 text:table-of-content-source
    let mut out = format!(
        r#"<text:table-of-content text:name="Contents{n}" bo:code="{}"><text:table-of-content-source text:outline-level="{last}" text:use-index-marks="false">"#,
        escape(code)
    );
    let (link, link_end) = if has("\\h") {
        (
            "<text:index-entry-link-start/>",
            "<text:index-entry-link-end/>",
        )
    } else {
        ("", "")
    };
    let page = if has("\\n") {
        ""
    } else {
        r#"<text:index-entry-tab-stop style:type="right" style:leader-char="."/><text:index-entry-page-number/>"#
    };
    for l in 1..=last {
        // §8.3.3 text:table-of-content-entry-template
        out.push_str(&format!(
            r#"<text:table-of-content-entry-template text:outline-level="{l}" text:style-name="{}">{link}<text:index-entry-text/>{page}{link_end}</text:table-of-content-entry-template>"#,
            style(l)
        ));
    }
    out + "</text:table-of-content-source><text:index-body>"
}

/// Everything after its paragraphs.
pub(crate) const CLOSE: &str = "</text:index-body></text:table-of-content>";

/// The code of the field a `text:table-of-content` stands for; `None` for one that is not made
/// from the headings.
pub(crate) fn code(e: &Element) -> Option<String> {
    if let Some(c) = e.attr(BO, "code").filter(|c| is_contents(c)) {
        return Some(c.to_owned());
    }
    let source = e.child(TEXT, "table-of-content-source")?;
    if source.attr(TEXT, "use-outline-level") == Some("false") {
        return None;
    }
    let last = source
        .attr(TEXT, "outline-level")
        .and_then(|n| n.parse::<u8>().ok())
        .map_or(9, |n| n.clamp(1, 9));
    let links = source
        .child(TEXT, "table-of-content-entry-template")
        .is_none_or(|t| t.child(TEXT, "index-entry-link-start").is_some());
    let links = if links { "\\h " } else { "" };
    Some(format!(" TOC \\o \"1-{last}\" {links}\\z \\u "))
}

fn run(content: Vec<RunContent>) -> Run {
    Run {
        props: RunProps::default(),
        content,
    }
}

/// Puts the start of the field `code` before the text of `p`, inside the controls around it.
pub(crate) fn begin(p: &mut Paragraph, code: &str) {
    let control = |r: &Run| matches!(r.content[..], [RunContent::ControlStart(_)]);
    let at = p.runs.iter().take_while(|r| control(r)).count();
    let marks = fields::begin(code).into_iter();
    p.runs.splice(
        at..at,
        marks.chain([fields::fld("separate")]).map(|c| run(vec![c])),
    );
}

/// Puts the end of the field after the text of `p`.
pub(crate) fn end(p: &mut Paragraph) {
    let control = |r: &Run| matches!(r.content[..], [RunContent::ControlEnd(_)]);
    let tail = p.runs.iter().rev().take_while(|r| control(r)).count();
    let at = p.runs.len() - tail;
    p.runs.insert(at, run(vec![fields::fld("end")]));
}
