//! Paragraph addressing and the *index text* shared by layout and editing.
//!
//! Every paragraph has an index text: the concatenation of its run contents
//! where text contributes its characters and every other editable object one
//! placeholder character (U+FFFC for pictures/fields/notes/equations, `\t`, U+2028 for
//! line breaks, U+000C for page breaks …). Other verbatim markup contributes nothing.
//! Caret positions are byte offsets into this text.

use crate::write::{Block, Document, Image, Paragraph, RunContent};

/// Placeholder for an inline object.
pub const OBJECT: char = '\u{FFFC}';

/// `true` for verbatim markup that is an Office Math zone (ECMA-376 Part 1, §22.1.2.77 oMath,
/// §22.1.2.78 oMathPara): it is laid out and edited as one inline object.
#[must_use]
pub fn is_math_xml(xml: &str) -> bool {
    let name = xml
        .trim_start()
        .strip_prefix('<')
        .and_then(|s| {
            s.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
        })
        .unwrap_or("");
    matches!(name.rsplit(':').next(), Some("oMath" | "oMathPara"))
}

/// An alignment tab (ECMA-376 Part 1, §17.3.3.23 ptab): the text after it is aligned to the
/// margins or the indents whatever the tab stops of the paragraph are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignTab {
    /// Left, centre or right (§17.18.71 `ST_PTabAlignment`).
    pub align: crate::TabAlign,
    /// Relative to the margins, else to the paragraph's indents (§17.18.73 `ST_PTabRelativeTo`).
    pub margin: bool,
    /// Leader (§17.18.72 `ST_PTabLeader`).
    pub leader: crate::TabLeader,
}

impl AlignTab {
    /// The element of the file.
    #[must_use]
    pub fn to_xml(self) -> String {
        use crate::{TabAlign, TabLeader};
        let align = match self.align {
            TabAlign::Center => "center",
            TabAlign::Right => "right",
            _ => "left",
        };
        let leader = match self.leader {
            TabLeader::Dot => "dot",
            TabLeader::Hyphen => "hyphen",
            TabLeader::Underscore => "underscore",
            TabLeader::None => "none",
        };
        let to = if self.margin { "margin" } else { "indent" };
        format!("<w:ptab w:relativeTo=\"{to}\" w:alignment=\"{align}\" w:leader=\"{leader}\"/>")
    }
}

/// The alignment tab verbatim run content holds, `None` for anything else.
#[must_use]
pub fn align_tab(xml: &str) -> Option<AlignTab> {
    use crate::{TabAlign, TabLeader};
    let tag = xml.trim_start().strip_prefix('<')?.split('>').next()?;
    let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
    if name.rsplit(':').next() != Some("ptab") {
        return None;
    }
    let attr = |key: &str| {
        let rest = &tag[tag.find(key)? + key.len()..];
        let rest = rest.trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        rest[1..].split(quote).next()
    };
    Some(AlignTab {
        align: match attr("alignment") {
            Some("center") => TabAlign::Center,
            Some("right") => TabAlign::Right,
            _ => TabAlign::Left,
        },
        margin: attr("relativeTo") != Some("indent"),
        leader: match attr("leader") {
            Some("dot" | "middleDot") => TabLeader::Dot,
            Some("hyphen") => TabLeader::Hyphen,
            Some("underscore") => TabLeader::Underscore,
            _ => TabLeader::None,
        },
    })
}

/// `true` for verbatim run content that is a phonetic guide (ECMA-376 Part 1,
/// §17.3.3.25 ruby): it is laid out and edited as one inline object.
#[must_use]
pub fn is_ruby_xml(xml: &str) -> bool {
    let name = xml
        .trim_start()
        .strip_prefix('<')
        .and_then(|s| {
            s.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
        })
        .unwrap_or("");
    name.rsplit(':').next() == Some("ruby")
}

/// The symbol character verbatim run content holds (ECMA-376 Part 1, §17.3.3.30 sym): its font
/// and character. One of a symbol font may be written with or without the private use offset
/// U+F000; `None` for anything else.
#[must_use]
pub fn symbol_char(xml: &str) -> Option<(String, char)> {
    let tag = xml.trim_start().strip_prefix('<')?.split('>').next()?;
    let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
    if name.rsplit(':').next() != Some("sym") {
        return None;
    }
    let attr = |key: &str| {
        let rest = &tag[tag.find(key)? + key.len()..];
        let rest = rest.trim_start().strip_prefix('=')?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        rest[1..].split(quote).next()
    };
    let font = attr(":font")?.replace("&amp;", "&");
    let code = u32::from_str_radix(attr(":char")?.trim(), 16).ok()?;
    let c = char::from_u32(code).filter(|c| !c.is_control())?;
    let lower = font.to_ascii_lowercase();
    let of_signs = lower == "symbol" || lower == "webdings" || lower.starts_with("wingdings");
    let c = match code {
        0x20..=0xFF if of_signs => char::from_u32(0xF000 + code)?,
        _ => c,
    };
    Some((font, c))
}

/// Index-text representation of one content item.
pub fn item_text(c: &RunContent) -> String {
    match c {
        RunContent::Markup(r) if is_math_xml(&r.xml) => OBJECT.to_string(),
        RunContent::Opaque(r) if is_ruby_xml(&r.xml) || symbol_char(&r.xml).is_some() => {
            OBJECT.to_string()
        }
        RunContent::Opaque(r) if align_tab(&r.xml).is_some() => "\t".into(),
        RunContent::Text(t) => t.clone(),
        RunContent::Tab => "\t".into(),
        RunContent::LineBreak => "\u{2028}".into(),
        RunContent::PageBreak => "\u{000C}".into(),
        RunContent::ColumnBreak => "\u{000B}".into(),
        RunContent::NoBreakHyphen => "\u{2011}".into(),
        RunContent::SoftHyphen => "\u{00AD}".into(),
        // A check box / drop-down form field is one object; a text field's result is text.
        RunContent::FormField(f) if f.is_text() => String::new(),
        RunContent::Image(_)
        | RunContent::Field { .. }
        | RunContent::FormField(_)
        | RunContent::FootnoteRef(_)
        | RunContent::EndnoteRef(_)
        | RunContent::NoteMark => OBJECT.to_string(),
        RunContent::FormEnd
        | RunContent::Opaque(_)
        | RunContent::Markup(_)
        | RunContent::CommentStart(_)
        | RunContent::CommentEnd(_)
        | RunContent::CommentRef(_)
        | RunContent::ControlStart(_)
        | RunContent::ControlEnd(_) => String::new(),
    }
}

/// Byte range of a content item in the paragraph index text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemSpan {
    /// 0-based index of the run in `Paragraph::runs`.
    pub run: usize,
    /// 0-based index of the item in that run's `content`.
    pub item: usize,
    /// Start byte offset in the index text (inclusive).
    pub start: usize,
    /// End byte offset in the index text (exclusive).
    pub end: usize,
}

/// Index text and item spans of a paragraph.
pub fn para_index(p: &Paragraph) -> (String, Vec<ItemSpan>) {
    let mut s = String::new();
    let mut spans = Vec::new();
    for (ri, r) in p.runs.iter().enumerate() {
        for (ii, c) in r.content.iter().enumerate() {
            let start = s.len();
            s.push_str(&item_text(c));
            spans.push(ItemSpan {
                run: ri,
                item: ii,
                start,
                end: s.len(),
            });
        }
    }
    (s, spans)
}

/// Index text only.
pub fn para_index_text(p: &Paragraph) -> String {
    para_index(p).0
}

/// The drawing at a body paragraph id and byte offset in its index text.
#[must_use]
pub fn body_drawing_at(doc: &Document, para: usize, at: usize) -> Option<&Image> {
    let p = para_by_id(doc, para)?;
    for span in para_index(p).1 {
        if span.start == at {
            if let RunContent::Image(image) = &p.runs[span.run].content[span.item] {
                return Some(image);
            }
        }
    }
    None
}

/// Address of the first text box of a linked story in the body, when unambiguous.
/// The returned pair is the body paragraph id and byte offset of its drawing.
/// A missing first-box id has the schema default zero; it is used only when exactly
/// one implicit candidate exists and no explicit root for zero was found.
#[must_use]
pub fn linked_text_box_root(doc: &Document, id: u16) -> Option<(usize, usize)> {
    let mut explicit = Vec::new();
    let mut implicit = Vec::new();
    let mut has_follower = false;
    for (para, path) in body_paragraphs(doc).iter().enumerate() {
        let Some(p) = para_at(doc, path) else {
            continue;
        };
        for span in para_index(p).1 {
            let RunContent::Image(image) = &p.runs[span.run].content[span.item] else {
                continue;
            };
            let Some(shape) = image.shape.as_deref() else {
                continue;
            };
            if shape
                .text_link
                .as_deref()
                .is_some_and(|link| link.id == id && link.seq > 0)
            {
                has_follower = true;
            }
            if shape.text.is_none() {
                continue;
            }
            match shape.text_link.as_deref() {
                Some(link) if link.id == id && link.seq == 0 => explicit.push((para, span.start)),
                None if id == 0 && !shape.vml => implicit.push((para, span.start)),
                _ => {}
            }
        }
    }
    match explicit.as_slice() {
        [root] => Some(*root),
        [] if has_follower && implicit.len() == 1 => implicit.first().copied(),
        _ => None,
    }
}

/// Addresses of a linked text-box story in sequence order, including its root.
/// Returns `None` if the root or a sequence number is ambiguous.
#[must_use]
pub fn linked_text_box_chain(doc: &Document, id: u16) -> Option<Vec<(usize, usize, u16)>> {
    let (para, at) = linked_text_box_root(doc, id)?;
    let mut chain = vec![(para, at, 0)];
    for (para, path) in body_paragraphs(doc).iter().enumerate() {
        let Some(p) = para_at(doc, path) else {
            continue;
        };
        for span in para_index(p).1 {
            let RunContent::Image(image) = &p.runs[span.run].content[span.item] else {
                continue;
            };
            let Some(link) = image.shape.as_deref().and_then(|s| s.text_link.as_deref()) else {
                continue;
            };
            if link.id == id && link.seq > 0 {
                chain.push((para, span.start, link.seq));
            }
        }
    }
    chain.sort_by_key(|entry| entry.2);
    if chain.windows(2).any(|pair| pair[0].2 == pair[1].2) {
        return None;
    }
    Some(chain)
}

/// Address of the text-box story that owns the drawing at `para` / `at`.
///
/// A linked follower has no `txbxContent` of its own: its editable content belongs to
/// the first member of the linked story.  An ordinary text box owns its own story.
/// `None` means that the address is not a text box, or that the linked story is
/// malformed/ambiguous and therefore cannot safely be edited as one story.
#[must_use]
pub fn text_box_story_root(doc: &Document, para: usize, at: usize) -> Option<(usize, usize)> {
    let image = body_drawing_at(doc, para, at)?;
    let shape = image.shape.as_deref()?;
    match shape.text_link.as_deref() {
        Some(link) if link.seq > 0 => {
            let chain = linked_text_box_chain(doc, link.id)?;
            chain
                .iter()
                .any(|&(p, offset, seq)| (p, offset, seq) == (para, at, link.seq))
                .then_some((chain[0].0, chain[0].1))
        }
        Some(_) | None if shape.text.is_some() => Some((para, at)),
        _ => None,
    }
}

/// Location of a body paragraph: `[section, block, (row, cell, block)*]`.
pub type ParaPath = Vec<usize>;

/// All body paragraphs in document order (descending into table cells).
/// The position in the returned vector is the paragraph id used by layout.
pub fn body_paragraphs(doc: &Document) -> Vec<ParaPath> {
    let mut out = Vec::new();
    for (si, s) in doc.sections.iter().enumerate() {
        collect(&s.blocks, &mut vec![si], &mut out);
    }
    out
}

pub(crate) fn collect(blocks: &[Block], prefix: &mut Vec<usize>, out: &mut Vec<ParaPath>) {
    for (bi, b) in blocks.iter().enumerate() {
        prefix.push(bi);
        match b {
            Block::Paragraph(_) => out.push(prefix.clone()),
            Block::Table(t) => {
                for (ri, r) in t.rows.iter().enumerate() {
                    for (ci, c) in r.cells.iter().enumerate() {
                        prefix.push(ri);
                        prefix.push(ci);
                        collect(&c.blocks, prefix, out);
                        prefix.pop();
                        prefix.pop();
                    }
                }
            }
            Block::Opaque(_) => {}
        }
        prefix.pop();
    }
}

/// Path of body paragraph `id` (its position in [`body_paragraphs`]), found without listing
/// every paragraph: typing in a long document looks the caret's paragraph up on each key.
pub fn para_path(doc: &Document, id: usize) -> Option<ParaPath> {
    let mut left = id;
    for (si, s) in doc.sections.iter().enumerate() {
        let mut prefix = vec![si];
        if let Some(p) = find_para(&s.blocks, &mut prefix, &mut left) {
            return Some(p);
        }
    }
    None
}

/// Body paragraph `id` (see [`para_path`]).
pub fn para_by_id(doc: &Document, id: usize) -> Option<&Paragraph> {
    para_at(doc, &para_path(doc, id)?)
}

/// Paragraphs in `blocks`, table cells included (as [`body_paragraphs`] counts them).
pub fn count_paras(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(_) => 1,
            Block::Table(t) => t
                .rows
                .iter()
                .flat_map(|r| &r.cells)
                .map(|c| count_paras(&c.blocks))
                .sum(),
            Block::Opaque(_) => 0,
        })
        .sum()
}

fn find_para(blocks: &[Block], prefix: &mut Vec<usize>, left: &mut usize) -> Option<ParaPath> {
    for (bi, b) in blocks.iter().enumerate() {
        match b {
            Block::Paragraph(_) => {
                if *left == 0 {
                    let mut p = prefix.clone();
                    p.push(bi);
                    return Some(p);
                }
                *left -= 1;
            }
            Block::Table(t) => {
                let n = count_paras(std::slice::from_ref(b));
                if *left >= n {
                    *left -= n;
                    continue;
                }
                prefix.push(bi);
                for (ri, r) in t.rows.iter().enumerate() {
                    for (ci, c) in r.cells.iter().enumerate() {
                        prefix.push(ri);
                        prefix.push(ci);
                        if let Some(p) = find_para(&c.blocks, prefix, left) {
                            return Some(p);
                        }
                        prefix.pop();
                        prefix.pop();
                    }
                }
                prefix.pop();
            }
            Block::Opaque(_) => {}
        }
    }
    None
}

/// Blocks container addressed by a path prefix (everything but the last block index).
pub fn blocks_at<'d>(doc: &'d Document, path: &[usize]) -> Option<&'d Vec<Block>> {
    let (&si, rest) = path.split_first()?;
    let mut blocks = &doc.sections.get(si)?.blocks;
    let mut rest = rest;
    while rest.len() >= 3 {
        let Block::Table(t) = blocks.get(rest[0])? else {
            return None;
        };
        blocks = &t.rows.get(rest[1])?.cells.get(rest[2])?.blocks;
        rest = &rest[3..];
    }
    if rest.is_empty() {
        Some(blocks)
    } else {
        None
    }
}

/// Mutable variant of [`blocks_at`].
pub fn blocks_at_mut<'d>(doc: &'d mut Document, path: &[usize]) -> Option<&'d mut Vec<Block>> {
    let (&si, rest) = path.split_first()?;
    descend_mut(&mut doc.sections.get_mut(si)?.blocks, rest)
}

/// Container at `rest` (`(table block, row, cell)*`) inside `blocks`.
pub(crate) fn descend_mut<'d>(
    mut blocks: &'d mut Vec<Block>,
    mut rest: &[usize],
) -> Option<&'d mut Vec<Block>> {
    while rest.len() >= 3 {
        let Block::Table(t) = blocks.get_mut(rest[0])? else {
            return None;
        };
        blocks = &mut t.rows.get_mut(rest[1])?.cells.get_mut(rest[2])?.blocks;
        rest = &rest[3..];
    }
    if rest.is_empty() {
        Some(blocks)
    } else {
        None
    }
}

/// Paragraph at a path.
pub fn para_at<'d>(doc: &'d Document, path: &[usize]) -> Option<&'d Paragraph> {
    let (last, prefix) = path.split_last()?;
    match blocks_at(doc, prefix)?.get(*last)? {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }
}

/// Mutable paragraph at a path.
pub fn para_at_mut<'d>(doc: &'d mut Document, path: &[usize]) -> Option<&'d mut Paragraph> {
    let (last, prefix) = path.split_last()?;
    match blocks_at_mut(doc, prefix)?.get_mut(*last)? {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::{Image, Run, RunProps, Section, Table};
    use crate::{Emu, Twips};

    /// §17.3.3.30 sym: one object of the text; its code may lack the private use offset.
    #[test]
    fn symbol_characters_are_read() {
        let of = |xml: &str| symbol_char(xml);
        let sym =
            |font: &str, code: &str| of(&format!("<w:sym w:font=\"{font}\" w:char=\"{code}\"/>"));
        assert_eq!(
            sym("Wingdings", "F0A8"),
            Some(("Wingdings".into(), '\u{F0A8}'))
        );
        assert_eq!(
            sym("Wingdings 2", "0052"),
            Some(("Wingdings 2".into(), '\u{F052}'))
        );
        assert_eq!(sym("Arial", "00D7"), Some(("Arial".into(), '\u{D7}')));
        assert_eq!(sym("Arial", "zz"), None);
        assert_eq!(of("<w:sym/>"), None);
        assert_eq!(of("<w:symbol w:font=\"A\" w:char=\"41\"/>"), None);
        let raw = crate::Raw::new("<w:sym w:char=\"F0A8\" w:font=\"Wingdings\"/>", 0);
        assert_eq!(item_text(&RunContent::Opaque(raw)), "\u{FFFC}");
    }

    #[test]
    fn linked_story_root_uses_body_offsets_and_avoids_ambiguous_defaults() {
        let picture = |link: Option<crate::TextBoxLink>| {
            RunContent::Image(Box::new(Image {
                label: None,
                media: String::new(),
                width: Emu(1),
                height: Emu(1),
                anchor: None,
                crop: None,
                rotation: 0,
                description: String::new(),
                format: None,
                src: None,
                ole: None,
                shape: Some(Box::new(crate::Shape {
                    text: link
                        .is_none_or(|link| link.seq == 0)
                        .then(|| vec![Block::Paragraph(Paragraph::default())]),
                    text_link: link.map(Box::new),
                    ..crate::Shape::default()
                })),
            }))
        };
        let paragraph = |link| {
            Block::Paragraph(Paragraph::new(
                crate::ParaProps::default(),
                vec![Run {
                    props: RunProps::default(),
                    content: vec![RunContent::Text("Việt".into()), picture(link)],
                }],
            ))
        };
        let mut doc = Document {
            sections: vec![Section::new(vec![
                paragraph(Some(crate::TextBoxLink { id: 42, seq: 0 })),
                paragraph(None),
            ])],
            ..Document::default()
        };
        assert_eq!(linked_text_box_root(&doc, 42), Some((0, "Việt".len())));
        assert_eq!(
            body_drawing_at(&doc, 0, "Việt".len())
                .unwrap()
                .shape
                .as_deref()
                .unwrap()
                .text_link
                .as_deref(),
            Some(&crate::TextBoxLink { id: 42, seq: 0 })
        );
        assert!(body_drawing_at(&doc, 0, 0).is_none());
        assert_eq!(linked_text_box_root(&doc, 0), None);
        doc.sections[0]
            .blocks
            .push(paragraph(Some(crate::TextBoxLink { id: 0, seq: 1 })));
        assert_eq!(linked_text_box_root(&doc, 0), Some((1, "Việt".len())));
        assert_eq!(
            linked_text_box_chain(&doc, 0),
            Some(vec![(1, "Việt".len(), 0), (2, "Việt".len(), 1)])
        );
        doc.sections[0]
            .blocks
            .push(paragraph(Some(crate::TextBoxLink { id: 42, seq: 2 })));
        doc.sections[0]
            .blocks
            .push(paragraph(Some(crate::TextBoxLink { id: 42, seq: 1 })));
        assert_eq!(
            linked_text_box_chain(&doc, 42),
            Some(vec![
                (0, "Việt".len(), 0),
                (4, "Việt".len(), 1),
                (3, "Việt".len(), 2)
            ])
        );
        doc.sections[0]
            .blocks
            .push(paragraph(Some(crate::TextBoxLink { id: 42, seq: 1 })));
        assert_eq!(linked_text_box_chain(&doc, 42), None);
        assert_eq!(
            text_box_story_root(&doc, 4, "Việt".len()),
            None,
            "a follower of an ambiguous chain must not edit an arbitrary root"
        );
        let mut vml = paragraph(None);
        let Block::Paragraph(p) = &mut vml else {
            unreachable!()
        };
        let RunContent::Image(image) = &mut p.runs[0].content[1] else {
            unreachable!()
        };
        image.shape.as_mut().unwrap().vml = true;
        doc.sections[0].blocks.push(vml);
        assert_eq!(linked_text_box_root(&doc, 0), Some((1, "Việt".len())));
        doc.sections[0].blocks.push(paragraph(None));
        assert_eq!(linked_text_box_root(&doc, 0), None);
        assert_eq!(linked_text_box_root(&doc, 99), None);
        doc.sections[0]
            .blocks
            .push(paragraph(Some(crate::TextBoxLink { id: 42, seq: 0 })));
        assert_eq!(linked_text_box_root(&doc, 42), None);
    }

    #[test]
    fn linked_follower_edits_the_root_story() {
        let image = |seq| {
            RunContent::Image(Box::new(Image {
                label: None,
                media: String::new(),
                width: Emu(1),
                height: Emu(1),
                anchor: None,
                crop: None,
                rotation: 0,
                description: String::new(),
                format: None,
                src: None,
                ole: None,
                shape: Some(Box::new(crate::Shape {
                    text: (seq == 0).then(|| vec![Block::Paragraph(Paragraph::default())]),
                    text_link: Some(Box::new(crate::TextBoxLink { id: 8, seq })),
                    ..crate::Shape::default()
                })),
            }))
        };
        let doc = Document {
            sections: vec![Section::new(vec![
                Block::Paragraph(Paragraph::new(
                    crate::ParaProps::default(),
                    vec![Run {
                        props: crate::RunProps::default(),
                        content: vec![image(0)],
                    }],
                )),
                Block::Paragraph(Paragraph::new(
                    crate::ParaProps::default(),
                    vec![Run {
                        props: crate::RunProps::default(),
                        content: vec![image(1)],
                    }],
                )),
            ])],
            ..Document::default()
        };
        assert_eq!(text_box_story_root(&doc, 0, 0), Some((0, 0)));
        assert_eq!(text_box_story_root(&doc, 1, 0), Some((0, 0)));
        assert_eq!(text_box_story_root(&doc, 2, 0), None);
    }

    #[test]
    fn index_text_and_paths() {
        let img = RunContent::Image(Box::new(Image {
            label: None,
            media: "/word/media/a.png".into(),
            width: Emu(1),
            height: Emu(1),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            src: None,
            ole: None,
        }));
        let p = Paragraph::new(
            crate::write::ParaProps::default(),
            vec![Run {
                props: RunProps::default(),
                content: vec![RunContent::Text("ab".into()), RunContent::Tab, img],
            }],
        );
        let (t, spans) = para_index(&p);
        assert_eq!(t, "ab\t\u{FFFC}");
        assert_eq!(spans[2].start, 3);
        let mut table = Table::simple(1, 2, Twips(1000));
        if let Block::Table(_) = Block::Table(table.clone()) {}
        table.rows[0].cells[1]
            .blocks
            .push(Block::Paragraph(p.clone()));
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(p), Block::Table(table)])],
            ..Default::default()
        };
        let paths = body_paragraphs(&doc);
        assert_eq!(
            paths,
            vec![
                vec![0, 0],
                vec![0, 1, 0, 0, 0],
                vec![0, 1, 0, 1, 0],
                vec![0, 1, 0, 1, 1]
            ]
        );
        assert_eq!(
            para_index_text(para_at(&doc, &paths[3]).unwrap()),
            "ab\t\u{FFFC}"
        );
        assert!(para_at(&doc, &[0, 1]).is_none());
        // The direct lookup finds the same paths, with and without tables to skip.
        let mut big = doc.clone();
        big.sections.push(doc.sections[0].clone());
        let all = body_paragraphs(&big);
        for (id, path) in all.iter().enumerate() {
            assert_eq!(para_path(&big, id).as_ref(), Some(path), "paragraph {id}");
        }
        assert_eq!(para_path(&big, all.len()), None);
        assert!(para_by_id(&big, 3).is_some());
    }
}
