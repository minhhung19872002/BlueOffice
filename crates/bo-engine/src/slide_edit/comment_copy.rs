//! Comments of copied slides: modern ones ([MS-PPTX] §2.1.3 comment part) name their slide by
//! its id, and both kinds name their authors by an id in a part of the presentation, which a
//! slide from another deck brings along.

use super::ops::Tx;
use super::R;
use bo_model::slide::{Presentation, RawPart, Rel, Slide};
use bo_pptx::comments::{
    read_authors, read_legacy_authors, CommentAuthor, LegacyAuthor, CT_AUTHORS, CT_COMMENTS,
    REL_AUTHORS, REL_COMMENTS, REL_LEGACY_AUTHORS, REL_LEGACY_COMMENTS,
};

/// Content type of a legacy comment authors part (ECMA-376 Part 1, §13.3.1).
const CT_LEGACY_AUTHORS: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
const LEGACY_AUTHORS_PART: &str = "/ppt/commentAuthors.xml";

/// Who wrote the comments of a deck.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct People {
    modern: Vec<CommentAuthor>,
    legacy: Vec<LegacyAuthor>,
}

fn part_of(rels: &[Rel], owner: &str, kind: &str) -> Option<String> {
    let r = rels.iter().find(|r| r.rel_type == kind && !r.external)?;
    Some(bo_opc::resolve_target(owner, &r.target))
}

const PRESENTATION: &str = "/ppt/presentation.xml";

impl People {
    pub fn of(pres: &Presentation) -> People {
        let part = |kind| {
            let name = part_of(&pres.info.rels, PRESENTATION, kind)?;
            Some((pres.part_data(&name)?, name))
        };
        People {
            modern: part(REL_AUTHORS)
                .map(|(d, n)| read_authors(d, &n))
                .unwrap_or_default(),
            legacy: part(REL_LEGACY_AUTHORS)
                .map(|(d, n)| read_legacy_authors(d, &n))
                .unwrap_or_default(),
        }
    }
}

/// Ids for slides that are put into `pres`, above those it has.
pub(super) fn give_ids(pres: &Presentation, slides: &mut [Slide]) {
    let top = pres.slides.iter().map(|s| s.slide_id).max().unwrap_or(0);
    let mut next = top.max(255);
    for s in slides {
        // ECMA-376 Part 1, §19.7.13 ST_SlideId: below 2^31.
        next = next.saturating_add(1).min(0x7FFF_FFFF);
        s.slide_id = next;
    }
}

/// The part of the modern comments of `s` among the copied `parts`.
fn comments_of<'a>(s: &Slide, parts: &'a mut [RawPart], kind: &str) -> Option<&'a mut RawPart> {
    let name = part_of(&s.info.rels, &s.info.part_name, kind)?;
    parts
        .iter_mut()
        .find(|p| p.name.eq_ignore_ascii_case(&name))
}

/// Rewrites the values of the attribute `name` in `data`.
fn turn(data: &mut Vec<u8>, name: &str, f: impl Fn(&str) -> Option<String>) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let start = format!(" {name}=\"");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&start) {
        let (head, tail) = rest.split_at(at + start.len());
        out.push_str(head);
        let end = tail.find('"').unwrap_or(tail.len());
        out.push_str(&f(&tail[..end]).unwrap_or_else(|| tail[..end].to_owned()));
        rest = &tail[end..];
    }
    out.push_str(rest);
    *data = out.into_bytes();
}

/// The modern comments of the copy `s` of slide `old` name the copy (`pc:sldMk@sldId`).
pub(super) fn name_slide(s: &Slide, old: u32, parts: &mut [RawPart]) {
    if let Some(p) = comments_of(s, parts, REL_COMMENTS) {
        if p.content_type.as_deref() == Some(CT_COMMENTS) {
            turn(&mut p.data, "sldId", |v| {
                (v == old.to_string()).then(|| s.slide_id.to_string())
            });
        }
    }
}

/// Brings the authors `from` of the comments of `slides`, whose comment parts are in `parts`,
/// into this deck.
pub(super) fn bring_people(
    tx: &mut Tx<'_>,
    from: &People,
    slides: &[Slide],
    parts: &mut [RawPart],
) -> R<()> {
    let has = |kind: &str| {
        let mut all = slides.iter().flat_map(|s| &s.info.rels);
        all.any(|r| r.rel_type == kind && !r.external)
    };
    let here = People::of(tx.pres);
    if has(REL_COMMENTS) {
        let mut all = here.modern;
        let old = all.len();
        for a in &from.modern {
            if all.iter().all(|b| b.id != a.id) {
                all.push(a.clone());
            }
        }
        if all.len() > old {
            let xml = bo_pptx::comments::authors_xml(&all);
            super::comments::store_people(tx, REL_AUTHORS, "/ppt/authors.xml", CT_AUTHORS, xml)?;
        }
    }
    if has(REL_LEGACY_COMMENTS) {
        // Numbers of the authors there → here.
        let mut ids: Vec<(String, String)> = Vec::new();
        let mut all = here.legacy;
        let old = all.len();
        for a in &from.legacy {
            let id = if let Some(b) = all.iter().find(|b| b.name == a.name) {
                b.id
            } else {
                let id = if all.iter().all(|b| b.id != a.id) {
                    a.id
                } else {
                    let top = all.iter().map(|b| b.id).max().unwrap_or(0);
                    top.saturating_add(1)
                };
                all.push(LegacyAuthor { id, ..a.clone() });
                id
            };
            ids.push((a.id.to_string(), id.to_string()));
        }
        for s in slides {
            if let Some(p) = comments_of(s, parts, REL_LEGACY_COMMENTS) {
                turn(&mut p.data, "authorId", |v| {
                    ids.iter().find(|(a, _)| a == v).map(|(_, b)| b.clone())
                });
            }
        }
        if all.len() > old {
            let xml = legacy_authors_xml(tx.pres, &all[old..]);
            super::comments::store_people(
                tx,
                REL_LEGACY_AUTHORS,
                LEGACY_AUTHORS_PART,
                CT_LEGACY_AUTHORS,
                xml,
            )?;
        }
    }
    Ok(())
}

/// The legacy authors part (§19.4.3 cmAuthorLst) with `new` after those it has.
fn legacy_authors_xml(pres: &Presentation, new: &[LegacyAuthor]) -> String {
    let esc = |s: &str| bo_opc::xml::escape(s).to_string();
    let list: String = new
        .iter()
        .map(|a| {
            // lastIdx is above the numbers of the comments that came along.
            format!(
                r#"<p:cmAuthor id="{}" name="{}" initials="{}" lastIdx="1000" clrIdx="{}"/>"#,
                a.id,
                esc(&a.name),
                esc(&a.initials),
                a.id
            )
        })
        .collect();
    let old = part_of(&pres.info.rels, PRESENTATION, REL_LEGACY_AUTHORS)
        .and_then(|n| pres.part_data(&n))
        .and_then(|d| std::str::from_utf8(d).ok());
    let end = "</p:cmAuthorLst>";
    match old.and_then(|t| t.rfind(end).map(|at| (t, at))) {
        Some((t, at)) => format!("{}{list}{}", &t[..at], &t[at..]),
        None => format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmAuthorLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">{list}{end}"#
        ),
    }
}
