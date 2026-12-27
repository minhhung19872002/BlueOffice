//! HTML clipboard format: export of copied content, and what browsers and other applications
//! put there as content to paste (read by `bo-html`).

use crate::effective_run;
use crate::table::{span, starts};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use bo_model::index::is_math_xml;
use bo_model::{
    Alignment, Block, Border, CellVAlign, Document, Emu, Image, Paragraph, RunContent, RunProps,
    Table, Twips, Underline, VMerge, VertAlign,
};

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

fn css_of(r: &RunProps) -> String {
    let mut css = Vec::new();
    if let Some(f) = &r.font {
        css.push(format!("font-family:'{}'", f.replace('\'', "")));
    }
    if let Some(s) = r.size {
        css.push(format!("font-size:{}pt", s.to_pt()));
    }
    if r.bold == Some(true) {
        css.push("font-weight:bold".into());
    }
    if r.italic == Some(true) {
        css.push("font-style:italic".into());
    }
    let mut deco = Vec::new();
    if r.underline.is_some_and(|u| u != Underline::None) {
        deco.push("underline");
    }
    if r.strike == Some(true) || r.double_strike == Some(true) {
        deco.push("line-through");
    }
    if !deco.is_empty() {
        css.push(format!("text-decoration:{}", deco.join(" ")));
    }
    if let Some(c) = r.color {
        css.push(format!("color:#{}", c.to_hex()));
    }
    if let Some(c) = r.highlight.or(r.shading) {
        css.push(format!("background-color:#{}", c.to_hex()));
    }
    css.join(";")
}

/// Serialize blocks as an HTML fragment (effective formatting inlined as CSS).
/// A page can only end with a whole paragraph: where the content does not, it says so.
pub fn to_html(doc: &Document, blocks: &[Block]) -> String {
    let mut out = String::from("<meta charset=\"utf-8\">");
    if let [Block::Paragraph(p)] = blocks {
        // Text that joins other text.
        out.push_str("<span>");
        write_runs(doc, p, &mut out);
        out.push_str("</span>");
        return out;
    }
    out.push_str(if is_open(blocks) { OPEN } else { "<div>" });
    let end = blocks.len() - usize::from(!is_open(blocks) && blocks.len() > 1);
    write_blocks(doc, &blocks[..end], &mut out);
    out.push_str("</div>");
    out
}

/// Start of a page of ours whose last paragraph joins the text after it.
const OPEN: &str = "<div data-bo-open=\"\">";

/// The last block is text that joins what follows.
pub(crate) fn is_open(blocks: &[Block]) -> bool {
    !matches!(blocks.last(), Some(Block::Paragraph(p)) if p.runs.is_empty())
}

fn write_blocks(doc: &Document, blocks: &[Block], out: &mut String) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => write_paragraph(doc, p, out),
            Block::Table(t) => write_table(doc, t, out),
            Block::Opaque(_) => {}
        }
    }
}

fn line_css(side: &str, b: Option<&Border>) -> Option<String> {
    let b = b?;
    if matches!(b.style.as_str(), "nil" | "none") {
        return Some(format!("border-{side}:none"));
    }
    let style = match b.style.as_str() {
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" => "dashed",
        _ => "solid",
    };
    let color = b
        .color
        .map_or("windowtext".into(), |c| format!("#{}", c.to_hex()));
    // §17.18.2 `w:sz` counts eighths of a point.
    let pt = f64::from(b.size.clamp(2, 96)) / 8.0;
    Some(format!("border-{side}:{pt}pt {style} {color}"))
}

/// The lines of a table: its own or those of its style.
pub(crate) fn table_lines(doc: &Document, t: &Table) -> Option<bo_model::Borders> {
    t.props.borders.clone().or_else(|| {
        let id = t.props.style.as_deref()?;
        let chain = doc.styles.chain(id);
        chain
            .iter()
            .rev()
            .find_map(|s| s.tblpr.as_ref()?.borders.clone())
    })
}

/// A table with its merged cells (§17.4.17 gridSpan, §17.4.85 vMerge), widths, lines and fills.
fn write_table(doc: &Document, t: &Table, out: &mut String) {
    let lines = table_lines(doc, t);
    out.push_str("<table cellspacing=\"0\" cellpadding=\"0\" style=\"border-collapse:collapse\">");
    let last = t.rows.len().saturating_sub(1);
    for (ri, r) in t.rows.iter().enumerate() {
        out.push_str("<tr>");
        let at = starts(r);
        for (ci, (c, &g)) in r.cells.iter().zip(&at).enumerate() {
            if c.props.v_merge == Some(VMerge::Continue) {
                continue;
            }
            let cols = span(c);
            let rows = if c.props.v_merge == Some(VMerge::Restart) {
                1 + t.rows[ri + 1..]
                    .iter()
                    .take_while(|r| {
                        starts(r)
                            .iter()
                            .zip(&r.cells)
                            .any(|(&s, c)| s == g && c.props.v_merge == Some(VMerge::Continue))
                    })
                    .count()
            } else {
                1
            };
            out.push_str("<td");
            if cols > 1 {
                out.push_str(&format!(" colspan=\"{cols}\""));
            }
            if rows > 1 {
                out.push_str(&format!(" rowspan=\"{rows}\""));
            }
            let mut css = vec!["padding:0 5.4pt".to_owned()];
            let width: i32 = t.grid.iter().skip(g).take(cols).map(|w| w.0).sum();
            if width > 0 {
                css.push(format!("width:{}pt", f64::from(width) / 20.0));
            }
            css.push(format!(
                "vertical-align:{}",
                match c.props.v_align {
                    Some(CellVAlign::Center) => "middle",
                    Some(CellVAlign::Bottom) => "bottom",
                    _ => "top",
                }
            ));
            if let Some(f) = c.props.shading {
                css.push(format!("background-color:#{}", f.to_hex()));
            }
            let own = c.props.borders.as_ref();
            let all = lines.as_ref();
            let edge =
                |outer: bool, own: Option<&Border>, o: Option<&Border>, i: Option<&Border>| {
                    own.or(if outer { o } else { i }).cloned()
                };
            let sides = [
                (
                    "top",
                    edge(
                        ri == 0,
                        own.and_then(|b| b.top.as_ref()),
                        all.and_then(|b| b.top.as_ref()),
                        all.and_then(|b| b.inside_h.as_ref()),
                    ),
                ),
                (
                    "left",
                    edge(
                        ci == 0,
                        own.and_then(|b| b.left.as_ref()),
                        all.and_then(|b| b.left.as_ref()),
                        all.and_then(|b| b.inside_v.as_ref()),
                    ),
                ),
                (
                    "bottom",
                    edge(
                        ri + rows > last,
                        own.and_then(|b| b.bottom.as_ref()),
                        all.and_then(|b| b.bottom.as_ref()),
                        all.and_then(|b| b.inside_h.as_ref()),
                    ),
                ),
                (
                    "right",
                    edge(
                        ci + 1 == r.cells.len(),
                        own.and_then(|b| b.right.as_ref()),
                        all.and_then(|b| b.right.as_ref()),
                        all.and_then(|b| b.inside_v.as_ref()),
                    ),
                ),
            ];
            css.extend(sides.iter().filter_map(|(s, b)| line_css(s, b.as_ref())));
            out.push_str(&format!(" style=\"{}\">", css.join(";")));
            write_blocks(doc, &c.blocks, out);
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
}

/// A picture as data of the page itself, when browsers can show its kind. One that is cropped
/// is left out: the page would hand out what was cut off.
fn write_picture(doc: &Document, i: &Image, out: &mut String) {
    let Some(bytes) = doc.media.get(&i.media).filter(|_| i.crop.is_none()) else {
        return;
    };
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpeg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return,
    };
    // 9525 EMU are a pixel of 1/96 inch.
    let px = |v: Emu| (v.0 / 9525).max(1);
    out.push_str(&format!(
        "<img src=\"data:image/{kind};base64,{}\" width=\"{}\" height=\"{}\" alt=\"{}\">",
        STANDARD.encode(bytes.as_slice()),
        px(i.width),
        px(i.height),
        esc(&i.description)
    ));
}

fn write_paragraph(doc: &Document, p: &Paragraph, out: &mut String) {
    let align = match p.props.align {
        Some(Alignment::Center) => "center",
        Some(Alignment::Right) => "right",
        Some(Alignment::Justify) => "justify",
        _ => "left",
    };
    out.push_str(&format!("<p style=\"margin:0;text-align:{align}\">"));
    write_runs(doc, p, out);
    out.push_str("</p>");
}

fn write_runs(doc: &Document, p: &Paragraph, out: &mut String) {
    for r in &p.runs {
        let eff = effective_run(doc, p, &r.props);
        let (open, close) = match eff.vert_align {
            Some(VertAlign::Superscript) => ("<sup>", "</sup>"),
            Some(VertAlign::Subscript) => ("<sub>", "</sub>"),
            _ => ("", ""),
        };
        let mut inner = String::new();
        for c in &r.content {
            match c {
                RunContent::Text(t) => inner.push_str(&esc(t)),
                RunContent::Tab => inner.push_str("<span style=\"white-space:pre\">\t</span>"),
                RunContent::LineBreak => inner.push_str("<br>"),
                RunContent::NoBreakHyphen => inner.push('\u{2011}'),
                RunContent::Field { cached, .. } => inner.push_str(&esc(cached)),
                RunContent::Image(i) => write_picture(doc, i, &mut inner),
                RunContent::Markup(m) if is_math_xml(&m.xml) => {
                    inner.push_str(&esc(&crate::clip::math_text(&m.xml)));
                }
                _ => {}
            }
        }
        if inner.is_empty() {
            continue;
        }
        let span = format!(
            "{open}<span style=\"{}\">{inner}</span>{close}",
            css_of(&eff)
        );
        match &eff.link {
            Some(l) if !l.starts_with('#') => {
                out.push_str(&format!("<a href=\"{}\">{span}</a>", esc(l)));
            }
            _ => out.push_str(&span),
        }
    }
}

// ------------------------------------------------------------------ import

/// Space below a paragraph of a web page that declares no margin: one line, as browsers show it.
const GAP: Twips = Twips(280);

/// HTML from the clipboard as content of another document. Nothing of it is run or fetched:
/// pictures come only as data of the page itself.
pub(crate) fn from_html(html: &str) -> Document {
    let mut page = bo_html::read_clipboard(html, GAP);
    // The mark of the last paragraph comes along, unless the text goes on.
    let closed = !html.contains("data-bo-open") && page.ends_block;
    if let Some(s) = page.doc.sections.first_mut().filter(|_| closed) {
        if let Some(Block::Paragraph(p)) = s.blocks.last() {
            if !p.runs.is_empty() {
                s.blocks.push(Block::Paragraph(Paragraph::default()));
            }
        }
    }
    page.doc
}

/// As [`from_html`] for HTML of our own, whose paragraphs have no space between them.
pub(crate) fn from_own_html(html: &str) -> Document {
    bo_html::read_clipboard(html, Twips(0)).doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::ParaProps;

    fn session() -> crate::Session {
        crate::Session::new(Document {
            sections: vec![bo_model::Section::new(vec![Block::Paragraph(
                Paragraph::default(),
            )])],
            ..Document::default()
        })
    }

    #[test]
    fn a_web_page_keeps_its_tables_lists_and_pictures() {
        let html = r#"<html><head><style>p{}</style></head><body><!--StartFragment--><p style="text-align:center">Xin <b>chào</b> <span style="color:#ff0000;font-size:16px;font-style:italic">thế&nbsp;giới</span></p><p>Dòng 1<br>Dòng 2 &amp; <a href="https://example.com">liên kết</a> <a href="javascript:x()">x</a></p><ul><li>một</li><li>hai</li></ul><table><tr><td>a</td><td>b</td></tr></table><p><img src="http://example.com/a.png" alt="ảnh"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA="></p><!--EndFragment--></body></html>"#;
        let mut s = session();
        s.paste_html(html).unwrap();
        let blocks = &s.doc().sections[0].blocks;
        let para = |i: usize| blocks[i].as_paragraph().unwrap();
        assert_eq!(para(0).plain_text(), "Xin chào thế\u{a0}giới");
        assert_eq!(para(1).plain_text(), "Dòng 1\u{2028}Dòng 2 & liên kết x");
        assert_eq!(para(0).props.align, Some(Alignment::Center));
        assert_eq!(para(0).runs[1].props.bold, Some(true));
        let red = &para(0).runs.last().unwrap().props;
        assert_eq!(red.color, Some(bo_model::Color { r: 255, g: 0, b: 0 }));
        assert_eq!(red.size, Some(bo_model::HalfPoints(24)));
        assert_eq!(red.italic, Some(true));
        let links: Vec<_> = (para(1).runs.iter())
            .filter_map(|r| r.props.link.as_deref())
            .collect();
        assert_eq!(links, ["https://example.com"]);
        let num = para(2).props.num.unwrap();
        assert_eq!(para(3).props.num, Some(num));
        assert!(s.doc().numbering.nums.iter().any(|n| n.id == num.num_id));
        assert_eq!(para(2).plain_text(), "một");
        assert!(matches!(&blocks[4], Block::Table(t) if t.rows[0].cells.len() == 2));
        assert_eq!(s.doc().media.len(), 1);
        assert_eq!(para(5).plain_text().trim_end_matches('\u{FFFC}'), "ảnh");
        s.undo();
        assert_eq!(*s.doc(), *session().doc());
    }

    #[test]
    fn a_heading_of_a_web_page_is_a_heading_of_the_document() {
        let mut s = session();
        s.paste_html("<h2>Mục</h2><p>chữ</p>").unwrap();
        let p = s.doc().sections[0].blocks[0].as_paragraph().unwrap();
        let id = p.props.style.as_deref().unwrap();
        let style = s.doc().style(id).unwrap();
        assert_eq!(style.name, "heading 2");
        assert_eq!(style.rpr, crate::builtin_style("Heading2").unwrap().rpr);
    }

    #[test]
    fn exports_html() {
        let doc = Document::default();
        let p = Paragraph::new(
            ParaProps {
                align: Some(Alignment::Right),
                ..Default::default()
            },
            vec![bo_model::Run::text(
                "a<b",
                RunProps {
                    bold: Some(true),
                    ..Default::default()
                },
            )],
        );
        // Text alone joins other text, in paragraphs it has their formatting.
        let b = Block::Paragraph(p);
        assert!(!to_html(&doc, std::slice::from_ref(&b)).contains("<p"));
        let empty = Block::Paragraph(Paragraph::default());
        let h = to_html(&doc, &[b, empty.clone()]);
        assert!(h.contains("text-align:right"));
        assert!(h.contains("font-weight:bold"));
        assert!(h.contains("a&lt;b"));
        // Our own HTML imports back.
        let back = from_html(&h);
        let blocks = &back.sections[0].blocks;
        assert_eq!(blocks[0].as_paragraph().unwrap().plain_text(), "a<b");
        assert_eq!(blocks[1..], [empty]);
    }

    #[test]
    fn tolerates_garbage() {
        for h in ["", "<<<>>>", "plain &bogus; text", "<table><td><ul><li>"] {
            session().paste_html(h).unwrap();
        }
    }
}
