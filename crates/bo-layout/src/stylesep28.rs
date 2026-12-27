//! Style separators laid out run-in (BlueDoc round 28): a paragraph whose mark is hidden
//! (ECMA-376 Part 1, §17.3.2.41 vanish) and marked as a style separator (§17.3.2.36
//! specVanish on the mark's run properties, §17.3.1.29) does not end its line — the next
//! paragraph continues on the same line, each keeping its own paragraph style (the reference
//! word processor's Ctrl+Alt+Enter, observed black-box: one line, the second paragraph's
//! text starting right after the first's, both sharing one baseline).
//!
//! Each paragraph keeps its own lines and body id (the caret maps as before): the second is
//! laid out with its first line indented to where the first paragraph's last line ends, and
//! the two lines are merged into one band on a common baseline.

use crate::blocks::{para_block, Band, Ctx, ParaBlock};
use crate::style::para_props;
use crate::types::LineSource;
use crate::LayoutError;
use bo_model::{Block, Document, Paragraph, Twips};

/// Whether the paragraph's mark is a style separator (hidden + `w:specVanish`).
pub(crate) fn is_style_separator(p: &Paragraph) -> bool {
    p.props.mark_run.as_deref().is_some_and(|m| {
        m.hidden == Some(true) && m.unknown.iter().any(|r| r.xml.contains("specVanish"))
    })
}

/// Whether block `k` of section `si` runs into the preceding style separator (it was laid
/// out with that paragraph and takes no room of its own).
pub(crate) fn joins_previous(doc: &Document, si: usize, k: usize) -> bool {
    let Some(blocks) = doc.sections.get(si).map(|s| &s.blocks) else {
        return false;
    };
    k > 0
        && matches!(blocks.get(k), Some(Block::Paragraph(_)))
        && matches!(blocks.get(k - 1), Some(Block::Paragraph(p)) if is_style_separator(p))
}

/// The paragraphs that follow block `k` of section `si` on its line: the run of paragraphs
/// after each style separator, starting at `k` (empty when `k` is not a separator).
pub(crate) fn run_in(doc: &Document, si: usize, k: usize) -> Vec<&Paragraph> {
    let mut out = Vec::new();
    let Some(blocks) = doc.sections.get(si).map(|s| &s.blocks) else {
        return out;
    };
    let mut i = k;
    while let Some(Block::Paragraph(p)) = blocks.get(i) {
        if !is_style_separator(p) {
            break;
        }
        match blocks.get(i + 1) {
            Some(Block::Paragraph(q)) => out.push(q),
            _ => break,
        }
        i += 1;
    }
    out
}

/// Lay `next` out after `pb` on the same line (see the module docs); `pb` already holds
/// the earlier paragraphs. The body id continues from `ctx.next_id`.
pub(crate) fn append(
    ctx: &mut Ctx<'_>,
    pb: &mut ParaBlock,
    next: &Paragraph,
    width: f32,
) -> Result<(), LayoutError> {
    let end_x = pb
        .lines
        .last()
        .and_then(|b| b.lines.first())
        .and_then(|l| l.carets.last().map(|c| c.1))
        .unwrap_or(0.0);
    let mut props = para_props(ctx.doc, next);
    // Right to left: from the right edge, as the indents.
    let end_x = if props.bidi == Some(true) {
        width - end_x
    } else {
        end_x
    };
    let left = props.indent_left.map_or(0.0, Twips::to_pt);
    // The first line starts where the separator's line ends.
    props.indent_first_line = Some(Twips(((end_x - left) * 20.0).round() as i32));
    let label = props
        .num
        .and_then(|n| crate::style::next_label(&mut ctx.lists, ctx.doc, n));
    let source = LineSource::Body(ctx.next_id - ctx.id_origin);
    ctx.next_id += 1;
    let nb = para_block(ctx, next, props, label, source, width, None, false, &[])?;
    let mut rest = nb.lines.into_iter();
    if let (Some(last), Some(first)) = (pb.lines.pop(), rest.next()) {
        pb.lines.push(merge(&last, &first));
    }
    pb.lines.extend(rest);
    pb.space_after = nb.space_after;
    pb.pure = false;
    pb.floats.extend(nb.floats);
    Ok(())
}

/// One band holding both lines on a common baseline.
fn merge(a: &Band, b: &Band) -> Band {
    let base = |x: &Band| x.lines.first().map_or(x.h, |l| l.baseline);
    let (ba, bb) = (base(a), base(b));
    let ascent = ba.max(bb);
    let descent = (a.h - ba).max(b.h - bb);
    let text_descent = (a.text_h - ba).max(b.text_h - bb);
    let brk = b.brk;
    let widow = a.widow_control || b.widow_control;
    let mut m = a.translated(0.0, ascent - ba);
    m.absorb(b.translated(0.0, ascent - bb));
    m.h = ascent + descent;
    m.text_h = ascent + text_descent;
    m.brk = brk;
    m.widow_control = widow;
    for l in &mut m.lines {
        if matches!(l.source, LineSource::Body(_)) && l.rotation.is_none() {
            l.top = 0.0;
            l.height = m.h;
        }
    }
    m
}
