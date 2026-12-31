//! Rich Text Format on the clipboard, for programs that offer or take nothing better (and for
//! the pictures of a word processor's web page, which only names files).

use crate::blocks::{for_each_paragraph_mut, for_each_table_mut};
use crate::drawn::{members_of, pack, picture_name, replace, rtf_kind, to_draw, Drawn, Member};
use crate::parcel::{each_list, plain_para, resolved};
use crate::parts::Source;
use crate::{effective_para, effective_run, html, paste, Session};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use bo_drawingml::dom;
use bo_model::index::is_math_xml;
use bo_model::ole::OleObject;
use bo_model::{Block, Document, Image, Paragraph, RunContent, Twips};
use bo_rtf::{Other, Picture};
use std::collections::HashMap;

/// Makes the data of an embedded object for RTF from the bytes of its part.
pub type Embed = dyn Fn(&OleObject, &[u8]) -> Option<Vec<u8>>;

/// A copy ([`crate::Clip::internal`]) is one embedded object and nothing else.
pub fn is_object(json: &str) -> bool {
    let Ok(clip) = paste::parse_clip(json) else {
        return false;
    };
    let mut objects = 0;
    let only = clip.blocks.iter().all(|b| match b {
        Block::Paragraph(p) => p.runs.iter().flat_map(|r| &r.content).all(|c| match c {
            RunContent::Image(i) => {
                objects += 1;
                i.ole.as_ref().is_some_and(|o| o.link.is_none())
            }
            _ => false,
        }),
        _ => false,
    });
    only && objects == 1
}

/// The content of a copy ([`crate::Clip::internal`]) as RTF. `draw` makes pictures of the
/// objects RTF has no other form for, `embed` the data of an embedded object from its part.
pub fn from_clip(
    json: &str,
    draw: &mut dyn FnMut(&Document, &[Image]) -> Drawn,
    embed: &Embed,
) -> Option<Vec<u8>> {
    let mut clip = paste::parse_clip(json).ok()?;
    let mut doc = clip.document()?;
    let look = Document {
        styles: doc.styles.clone(),
        default_run: doc.default_run.clone(),
        default_para: doc.default_para.clone(),
        numbering: doc.numbering.clone(),
        theme_fonts: doc.theme_fonts.clone(),
        design: doc.design.clone(),
        ..Document::default()
    };
    // Styles become direct formatting.
    each_list(&mut clip, &mut |blocks| {
        for_each_paragraph_mut(blocks, &mut |p| {
            let runs = (p.runs.iter())
                .map(|r| {
                    let mut n = resolved(&look, effective_run(&look, p, &r.props));
                    n.del.clone_from(&r.props.del);
                    n
                })
                .collect::<Vec<_>>();
            let props = effective_para(&look, &p.props);
            let num = props.num;
            p.props = plain_para(props);
            p.props.num = num;
            for (r, n) in p.runs.iter_mut().zip(runs) {
                r.props = n;
            }
        });
        for_each_table_mut(blocks, &mut |t| {
            t.props.borders = html::table_lines(&look, t);
        });
    });
    clip.move_notes(&mut doc);
    doc.comments = std::mem::take(&mut clip.comments);
    for c in &mut doc.comments {
        c.initials = Some(html::initials(c));
    }
    let mut blocks = clip.blocks;
    let closed = !html::is_open(&blocks) && blocks.len() > 1;
    if closed {
        blocks.pop();
    }
    let mut groups = HashMap::new();
    let mut objects = to_draw(&doc, &blocks, true);
    each_aside(&mut doc.clone(), &mut |_, b| {
        objects.extend(to_draw(&doc, b, true));
    });
    if !objects.is_empty() {
        let mut drawn = draw(&doc, &objects);
        pack(&Source::new(&doc, None), &doc, &objects, &mut drawn);
        for i in objects
            .iter()
            .filter(|i| i.anchor.is_some() && i.rotation == 0)
        {
            let all = members_of(&doc, i, &drawn);
            if !all.is_empty() && all.iter().all(|m| in_rtf(&doc, m)) {
                let all: Vec<_> = all.iter().map(|m| member(&look, m)).collect();
                groups.insert(picture_name(bo_model::fingerprint(i)), all);
            }
        }
        replace(&mut doc, &mut blocks, &drawn);
        each_aside(&mut doc, &mut |doc, b| replace(doc, b, &drawn));
    }
    let other = |c: &RunContent| match c {
        RunContent::Markup(m) if is_math_xml(&m.xml) => {
            let text = crate::clip::math_text(&m.xml);
            Some(match dom::parse(m.xml.as_bytes(), "equation") {
                Ok(xml) => Other::Math { xml, text },
                Err(_) => Other::Text(text),
            })
        }
        RunContent::Image(i) if i.ole.is_some() => {
            let ole = i.ole.as_deref()?;
            let data = embed(ole, doc.media.get(&ole.package)?)?;
            Some(Other::Object {
                class: ole.prog_id.clone(),
                data,
            })
        }
        RunContent::Image(i) if groups.contains_key(&i.media) => {
            groups.get(&i.media).cloned().map(Other::Group)
        }
        RunContent::Image(i) => {
            let s = crate::live::shape_of(i).filter(|_| i.anchor.is_some())?;
            Some(Other::Shape(crate::live::properties(i, s)))
        }
        _ => None,
    };
    Some(bo_rtf::write(&doc, &blocks, closed, &other))
}

/// RTF has the kinds of all pictures of `m`.
fn in_rtf(doc: &Document, m: &Member) -> bool {
    (m.image.media.is_empty() || !m.members.is_empty() || rtf_kind(doc, &m.image))
        && m.members.iter().all(|m| in_rtf(doc, m))
}

/// A shape of a group, its text with direct formatting.
fn member(look: &Document, m: &Member) -> bo_rtf::Member {
    let mut image = m.image.clone();
    if let Some(text) = image.shape.as_mut().and_then(|s| s.text.as_mut()) {
        for_each_paragraph_mut(text, &mut |p| {
            let runs: Vec<_> = (p.runs.iter())
                .map(|r| resolved(look, effective_run(look, p, &r.props)))
                .collect();
            for (r, n) in p.runs.iter_mut().zip(runs) {
                r.props = n;
            }
        });
    }
    let shape = crate::live::shape_of(&image).map(|s| crate::live::properties(&image, s));
    bo_rtf::Member {
        shape,
        at: m.at,
        members: m.members.iter().map(|m| member(look, m)).collect(),
        image,
    }
}

/// `f` with every text beside the main one: the notes and the comments.
fn each_aside(doc: &mut Document, f: &mut dyn FnMut(&mut Document, &mut Vec<Block>)) {
    let mut feet = std::mem::take(&mut doc.footnotes);
    let mut ends = std::mem::take(&mut doc.endnotes);
    let mut comments = std::mem::take(&mut doc.comments);
    let notes = feet.values_mut().chain(ends.values_mut());
    for b in notes.chain(comments.iter_mut().map(|c| &mut c.blocks)) {
        f(doc, b);
    }
    (doc.footnotes, doc.endnotes, doc.comments) = (feet, ends, comments);
}

/// A picture a page names by a file of the program it comes from.
struct Named {
    /// Place of the name in the page.
    at: std::ops::Range<usize>,
    /// Width and height it is shown with, when the page says so.
    size: (Option<i32>, Option<i32>),
}

fn attribute(tag: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let mut from = 0;
    loop {
        let i = from + tag.get(from..)?.find(name)?;
        let v = i + name.len();
        from = v;
        let before = tag.as_bytes().get(i.checked_sub(1)?)?;
        if !before.is_ascii_whitespace() || tag.as_bytes().get(v) != Some(&b'=') {
            continue;
        }
        let v = v + 1;
        let q = *tag.as_bytes().get(v)?;
        if matches!(q, b'"' | b'\'') {
            let end = tag.get(v + 1..)?.find(char::from(q))?;
            return Some(v + 1..v + 1 + end);
        }
        let rest = tag.get(v..)?;
        let end = rest.find(|c: char| c.is_whitespace() || c == '>');
        return Some(v..v + end.unwrap_or(rest.len()));
    }
}

fn named_pictures(page: &str) -> Vec<Named> {
    // The same places as in the page: only ASCII changes.
    let low = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = low.get(from..).and_then(|s| s.find("<img")) {
        let start = from + i;
        let end = low[start..].find('>').map_or(low.len(), |e| start + e + 1);
        from = end;
        let tag = &low[start..end];
        let Some(src) = attribute(tag, "src").filter(|r| tag[r.clone()].starts_with("file:"))
        else {
            continue;
        };
        let side = |name| {
            let px: i32 = tag.get(attribute(tag, name)?)?.parse().ok()?;
            // Pixels of 1/96 inch.
            px.checked_mul(15)
        };
        out.push(Named {
            at: start + src.start..start + src.end,
            size: (side("width"), side("height")),
        });
    }
    out
}

/// Which of `pictures` each of `named` is: in their order, or by their size when some are
/// missing on one side.
fn matched<'a>(named: &[Named], pictures: &'a [Picture]) -> Vec<Option<&'a Picture>> {
    if named.len() == pictures.len() {
        return pictures.iter().map(Some).collect();
    }
    let near = |a: Option<i32>, b: Twips| a.is_some_and(|a| (a - b.0).abs() <= 30);
    let mut next = 0;
    named
        .iter()
        .map(|n| {
            let rest = pictures.get(next..)?;
            let i =
                (rest.iter()).position(|p| near(n.size.0, p.width) && near(n.size.1, p.height))?;
            next += i + 1;
            rest.get(i)
        })
        .collect()
}

/// `page` with the pictures it only names taken from the RTF of the same copy. The files are
/// never opened. `None` when there is nothing to fill in.
pub fn fill_pictures(page: &str, rtf: &[u8]) -> Option<String> {
    let named = named_pictures(page);
    if named.is_empty() {
        return None;
    }
    let pictures = bo_rtf::pictures(rtf);
    let mut out = String::new();
    let mut from = 0;
    for (n, p) in named.iter().zip(matched(&named, &pictures)) {
        let Some(p) = p else { continue };
        out.push_str(page.get(from..n.at.start)?);
        out.push_str(&format!(
            "data:image/{};base64,{}",
            p.ext,
            STANDARD.encode(&p.bytes)
        ));
        from = n.at.end;
    }
    out.push_str(page.get(from..)?);
    (from > 0).then_some(out)
}

impl Session {
    /// All of `file`, the document a word processor made of its copy, as a copy of another
    /// document ([`crate::Clip::internal`]). `page` is the web page of the same copy: a document
    /// ends with a paragraph mark also where the copy does not.
    pub fn clip_of_file(file: Document, page: &str) -> Option<String> {
        let end = html::from_html(page);
        let end = end.sections.last().map_or(&[][..], |s| &s.blocks);
        let mut from = Session::new(file);
        from.set_clip_key("file");
        from.select_all();
        let mut clip = from.copied();
        let empty = |b: Option<&Block>| matches!(b, Some(Block::Paragraph(p)) if p.runs.is_empty());
        if matches!(end.last(), Some(Block::Table(_))) {
            if clip.blocks.len() > 1 && empty(clip.blocks.last()) {
                clip.blocks.pop();
            }
        } else if (end.is_empty() || empty(end.last()))
            && matches!(clip.blocks.last(), Some(Block::Paragraph(_)))
        {
            clip.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        clip.whole = false;
        let internal = from.clip_of(clip).internal;
        (!internal.is_empty()).then_some(internal)
    }

    /// The content of RTF as a copy of another document ([`crate::Clip::internal`]).
    pub fn clip_of_rtf(&self, rtf: &[u8]) -> Option<String> {
        if !bo_rtf::is_rtf(rtf) {
            return None;
        }
        let page = bo_rtf::read(rtf);
        let clip = self.clip_of_page(&page);
        (!clip.blocks.is_empty())
            .then(|| serde_json::to_string(&clip).ok())
            .flatten()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "rtf_tests.rs"]
mod tests;
