//! Content controls that hold plain text (ECMA-376 Part 1, §17.5.2: `text`, `comboBox`,
//! `dropDownList`, `date` and a control bound by `dataBinding`; [MS-DOCX] `w14:checkbox`). The
//! schema lets their `w:sdtContent` hold anything, but a document with a picture, a link, a field or
//! a second paragraph in one is refused (observed). A control that got such content is written as a
//! rich text control, which holds it.

use bo_model::{Block, ContentControl, ControlKind, Run, RunContent};

/// Which content a control takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Everything,
    /// Text, fields and links: a check box.
    NoObjects,
    Text,
}

fn takes(cc: &ContentControl) -> Takes {
    match &cc.kind {
        ControlKind::Checkbox { .. } => Takes::NoObjects,
        ControlKind::Text { .. }
        | ControlKind::ComboBox(_)
        | ControlKind::DropDown(_)
        | ControlKind::Date { .. } => Takes::Text,
        ControlKind::RichText if cc.data_binding.is_some() => Takes::Text,
        _ => Takes::Everything,
    }
}

fn fits(takes: Takes, run: &Run, item: &RunContent) -> bool {
    let object = match item {
        RunContent::Image(_)
        | RunContent::FootnoteRef(_)
        | RunContent::EndnoteRef(_)
        | RunContent::ControlStart(_) => true,
        RunContent::Opaque(r) => ["<w:drawing", "<w:pict", "<w:object", "<mc:AlternateContent"]
            .iter()
            .any(|t| r.xml.contains(t)),
        _ => false,
    };
    let rich = match item {
        RunContent::Field { .. }
        | RunContent::FormField(_)
        | RunContent::CommentStart(_)
        | RunContent::CommentEnd(_)
        | RunContent::CommentRef(_) => true,
        RunContent::Opaque(r) => ["<w:sym", "<w:ruby", "<w:fldChar"]
            .iter()
            .any(|t| r.xml.contains(t)),
        _ => run.props.link.is_some(),
    };
    match takes {
        Takes::Everything => true,
        Takes::NoObjects => !object,
        Takes::Text => !object && !rich,
    }
}

/// `cc` as a control for any content.
fn rich(cc: &ContentControl) -> ContentControl {
    ContentControl {
        kind: ControlKind::RichText,
        data_binding: None,
        ..cc.clone()
    }
}

/// For each control that starts inside a paragraph of `runs`: what to write instead of it, if its
/// content does not fit.
pub(crate) fn inline(runs: &[Run]) -> std::collections::VecDeque<Option<ContentControl>> {
    let mut items = runs
        .iter()
        .flat_map(|r| r.content.iter().map(move |c| (r, c)));
    let mut out = std::collections::VecDeque::new();
    while let Some((_, c)) = items.next() {
        let RunContent::ControlStart(cc) = c else {
            continue;
        };
        if cc.block {
            continue;
        }
        let takes = takes(cc);
        let fit = takes == Takes::Everything
            || (items.clone())
                .take_while(|(_, c)| !matches!(c, RunContent::ControlEnd(false)))
                .all(|(r, c)| fits(takes, r, c));
        out.push_back((!fit).then(|| rich(cc)));
    }
    out
}

/// The control started by item `skip` (counted over the runs) of the first of `blocks`: what to
/// write instead of it, if its content does not fit.
pub(crate) fn block(cc: &ContentControl, blocks: &[Block], skip: usize) -> Option<ContentControl> {
    let takes = takes(cc);
    if takes == Takes::Everything {
        return None;
    }
    let mut skip = skip + 1;
    for (n, b) in blocks.iter().enumerate() {
        let Block::Paragraph(p) = b else { continue };
        if n > 0 {
            return Some(rich(cc));
        }
        for (r, c) in p
            .runs
            .iter()
            .flat_map(|r| r.content.iter().map(move |c| (r, c)))
        {
            if skip > 0 {
                skip -= 1;
            } else if matches!(c, RunContent::ControlEnd(true)) {
                return None;
            } else if !fits(takes, r, c) {
                return Some(rich(cc));
            }
        }
    }
    None
}

/// A control around a table cell with `blocks`.
pub(crate) fn cell(cc: &ContentControl, blocks: &[Block]) -> Option<ContentControl> {
    let takes = takes(cc);
    let fit = takes == Takes::Everything
        || match blocks {
            [Block::Paragraph(p)] => {
                (p.runs.iter()).all(|r| r.content.iter().all(|c| fits(takes, r, c)))
            }
            _ => false,
        };
    (!fit).then(|| rich(cc))
}

/// A control around table rows.
pub(crate) fn row(cc: &ContentControl) -> Option<ContentControl> {
    (takes(cc) != Takes::Everything).then(|| rich(cc))
}
