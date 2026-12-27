//! Comments of slides between a `.pptx` ([MS-PPTX] threads with their authors) and an `.odp`
//! (`office:annotation`, one after the other).

use bo_model::slide::Presentation;
use bo_odf::OdpComment;
use bo_pptx::comments::{CommentAuthor, ModernComment, ModernReply};

use crate::guid::guid;
use crate::slide_edit::comments::comments_out;

/// The comments of slide `i` of `pres`, each thread followed by its replies.
pub(crate) fn flat(pres: &Presentation, i: usize) -> Vec<OdpComment> {
    let emu = |v: f64| {
        #[allow(clippy::cast_possible_truncation)]
        let v = (v * 12_700.0).round() as i64;
        v
    };
    comments_out(pres, i)
        .into_iter()
        .flat_map(|t| {
            let (pos, done) = (t.pos, t.done);
            t.comments
                .into_iter()
                .enumerate()
                .map(move |(k, c)| OdpComment {
                    author: c.author,
                    date: c.date,
                    text: c.text,
                    pos: pos.filter(|_| k == 0).map(|(x, y)| (emu(x), emu(y))),
                    reply: k > 0,
                    resolved: done && k == 0,
                })
        })
        .collect()
}

/// The threads of a slide; their authors are added to `people`.
pub(crate) fn threads(list: &[OdpComment], people: &mut Vec<CommentAuthor>) -> Vec<ModernComment> {
    let mut out: Vec<ModernComment> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for c in list {
        let name = Some(c.author.trim())
            .filter(|n| !n.is_empty())
            .unwrap_or("BlueOffice");
        let author_id = if let Some(a) = people.iter().find(|a| a.name == name) {
            a.id.clone()
        } else {
            let id = guid(&("author", name), &|g| people.iter().any(|a| a.id == g));
            people.push(CommentAuthor {
                id: id.clone(),
                name: name.to_owned(),
                initials: crate::slide_edit::comments::initials(name),
                user_id: name.to_owned(),
                provider_id: "None".into(),
            });
            id
        };
        let id = guid(&("comment", name, &c.date, &c.text), &|g| {
            ids.iter().any(|i| i == g)
        });
        ids.push(id.clone());
        let entry = ModernReply {
            id,
            author_id,
            // xsd:dateTime is not optional ([MS-PPTX] CT_Comment@created).
            created: Some(c.date.clone())
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "1970-01-01T00:00:00.000".into()),
            text: c.text.clone(),
            ..ModernReply::default()
        };
        match out.last_mut() {
            Some(t) if c.reply => t.replies.push(entry),
            _ => out.push(ModernComment {
                first: entry,
                resolved: c.resolved,
                pos: c.pos,
                ..ModernComment::default()
            }),
        }
    }
    out
}
