//! The paragraph a story must end with (ECMA-376 Part 1, §17.2.2 body, §17.4.66 tc).
//!
//! Files of other programs end with a table. Desktop word processors add an empty paragraph
//! after it when they open such a file (measured: body, also with the table in a content
//! control, text box, footnote, endnote, comment), so there is a place to write after the
//! table. They do not in headers and footers, and refuse a cell that ends with a table; here such
//! a cell is repaired. What was not in the file is not written until something is edited.

use bo_model::{Block, Paragraph, Raw};

/// Add the closing paragraph to a story that ends with a table.
pub(crate) fn close(blocks: &mut Vec<Block>) {
    if blocks.last().is_some_and(is_table) {
        let mut p = Paragraph::default();
        // Its source is nothing: that tells it from the paragraphs of the file.
        p.src = Some(Raw::new("", p.content_fingerprint()));
        blocks.push(Block::Paragraph(p));
    }
}

/// A table, or a content control kept as read whose last content is one.
fn is_table(b: &Block) -> bool {
    match b {
        Block::Table(_) => true,
        Block::Opaque(r) => {
            let mut x = r.xml.trim_end();
            if !x.starts_with("<w:sdt>") && !x.starts_with("<w:sdt ") {
                return false;
            }
            while let Some(rest) = ["</w:sdt>", "</w:sdtContent>"]
                .iter()
                .find_map(|end| x.strip_suffix(end))
            {
                x = rest.trim_end();
            }
            x.ends_with("</w:tbl>")
        }
        Block::Paragraph(_) => false,
    }
}

/// `p` was added by [`close`] and is as it was.
pub(crate) fn is_added(p: &Paragraph) -> bool {
    (p.src.as_ref()).is_some_and(|r| r.xml.is_empty() && r.fingerprint == p.content_fingerprint())
}

/// `blocks` or the cells in them have a paragraph of [`close`].
pub(crate) fn any_added(blocks: &[Block]) -> bool {
    blocks.iter().any(|b| match b {
        Block::Paragraph(p) => is_added(p),
        Block::Table(t) => (t.rows.iter().flat_map(|r| &r.cells)).any(|c| any_added(&c.blocks)),
        Block::Opaque(_) => false,
    })
}

/// The same markup, white space aside.
pub(crate) fn same_markup(a: &str, b: &str) -> bool {
    let bytes = |s: &'_ str| {
        s.bytes()
            .filter(|c| !c.is_ascii_whitespace())
            .collect::<Vec<u8>>()
    };
    bytes(a) == bytes(b)
}
