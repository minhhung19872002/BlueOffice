//! `BlueEditor` typing on a very long page: the drawing of the page made for the last key is
//! changed in place instead of being put together again.
//!
//! A block edit writes its paragraph as one balanced chunk per line after the page's prefix
//! (`typing_fast`). When only some chunks changed, the commands and characters of the chunks
//! before and after them, of the prefix and of the annotations are those of the last drawing:
//! the changed chunks alone are interpreted and spliced in. What the page looks like is the
//! same as from a full run (tested against it).
use crate::interp::{Interp, Shared, M};
use crate::{RenderExtra, RenderOptions, TextChar};
use bo_render::PageList;
use std::ops::Range;

/// A line chunk of the last drawing: its bytes, commands and characters.
struct Laid {
    bytes: Vec<u8>,
    commands: usize,
    chars: usize,
}

/// Where the parts of the last drawing of the page being typed in are.
pub(crate) struct LastDrawing {
    /// Names the drawing: the caller hands back this very one.
    serial: u64,
    index: usize,
    opts: RenderOptions,
    extra: RenderExtra,
    base: M,
    hidden: usize,
    /// Commands and characters before the first chunk.
    head: (usize, usize),
    chunks: Vec<Laid>,
    /// The content after the last chunk.
    after: Vec<u8>,
    /// Commands and characters of the whole drawing.
    total: (usize, usize),
}

/// The drawing being noted while the page is drawn in full.
#[derive(Default)]
pub(crate) struct Noting {
    head: Option<(usize, usize)>,
    chunks: Vec<Laid>,
    spoiled: bool,
}

impl Noting {
    /// The first chunk starts after `head` commands and characters.
    pub(crate) fn start(&mut self, head: (usize, usize)) {
        self.head = Some(head);
    }

    /// A chunk gave this many commands and characters; `kept` is whether it can stand alone.
    pub(crate) fn chunk(&mut self, bytes: &[u8], commands: usize, chars: usize, kept: bool) {
        self.spoiled |= !kept;
        self.chunks.push(Laid {
            bytes: bytes.to_vec(),
            commands,
            chars,
        });
    }
}

/// Whether the content of a page looks the same with `extra` as with the default: only its
/// annotations depend on the other settings.
pub(crate) fn plain_content(extra: &RenderExtra) -> bool {
    extra.text_color.is_none() && !extra.overprint && !extra.printing && extra.print_what.content()
}

impl crate::typing_fast::TypingCache {
    /// Remember the drawing just made.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn keep_last(
        &mut self,
        n: Noting,
        index: usize,
        (opts, extra): (RenderOptions, RenderExtra),
        base: M,
        hidden: usize,
        after: &[u8],
        total: (usize, usize),
    ) {
        self.serial += 1;
        self.last = n.head.filter(|_| !n.spoiled).map(|head| LastDrawing {
            serial: self.serial,
            index,
            opts,
            extra,
            base,
            hidden,
            head,
            chunks: n.chunks,
            after: after.to_vec(),
            total,
        });
    }
}

/// How many chunks at the start and at the end are the same in both.
fn same_ends(old: &[Laid], new: &[&[u8]]) -> (usize, usize) {
    let most = old.len().min(new.len());
    let a = (0..most).take_while(|&i| old[i].bytes == new[i]).count();
    let b = (1..=most - a)
        .take_while(|&i| old[old.len() - i].bytes == new[new.len() - i])
        .count();
    (a, b)
}

impl crate::PdfDocument {
    /// Names the last drawing of the page being typed in, for [`PdfDocument::retype`];
    /// `None` when it cannot be changed in place.
    #[must_use]
    pub fn typed_drawing(&self) -> Option<u64> {
        self.typing.last.as_ref().map(|l| l.serial)
    }

    /// Bring the drawing `serial` of page `index` up to date after a key: `list` and `chars`
    /// as [`PdfDocument::render_extra`] gave them. False when the page has to be drawn in full
    /// (they are then of no use any more).
    ///
    /// [`PdfDocument::retype`]: crate::PdfDocument::retype
    pub fn retype(
        &mut self,
        index: usize,
        (opts, extra): (RenderOptions, RenderExtra),
        serial: u64,
        list: &mut PageList,
        chars: &mut Vec<TextChar>,
    ) -> bool {
        self.retype_with(index, (opts, extra), serial, list, chars)
            .is_some()
    }

    fn retype_with(
        &mut self,
        index: usize,
        (opts, extra): (RenderOptions, RenderExtra),
        serial: u64,
        list: &mut PageList,
        chars: &mut Vec<TextChar>,
    ) -> Option<()> {
        let mut last = self.typing.last.take()?;
        let info = self.pages.get(index)?.clone();
        let base = crate::page_matrix(info.crop, info.rotate);
        let same = last.serial == serial
            && last.index == index
            && last.opts == opts
            && last.extra == extra
            && last.base == base
            && last.hidden == self.hidden.len()
            && last.total == (list.commands.len(), chars.len());
        let page = self.doc.get_dictionary(info.id).ok().filter(|_| same)?;
        let content = crate::page_content(&self.doc, page);
        // The prefix's own drawing must still be the one the page was put together from.
        let n = self
            .typing
            .split(index, &content)
            .filter(|_| self.typing.fresh(opts, base, self.hidden.len()))?;
        let rest = &content[n..];
        let ranges: Vec<Range<usize>> = self.typing.tail_chunks(rest)?.to_vec();
        let end = ranges.last()?.end;
        if rest[end..] != last.after[..] {
            return None;
        }
        let new: Vec<&[u8]> = ranges.iter().map(|r| &rest[r.clone()]).collect();
        let (a, b) = same_ends(&last.chunks, &new);
        let old = a..last.chunks.len() - b;
        let before = last.chunks[..a].iter().fold(last.head, add);
        let gone = last.chunks[old.clone()].iter().fold((0, 0), add);

        let resources =
            crate::inherited(&self.doc, page, b"Resources").and_then(|o| o.as_dict().ok());
        let mut shared = Shared {
            doc: &self.doc,
            fonts: &mut self.fonts,
            font_cache: &mut self.font_cache,
            images: &mut self.images,
            hidden: &self.hidden,
            opts,
        };
        let mut it = Interp::new(
            &mut shared,
            base,
            resources,
            (info.width, info.height),
            format!("p{index}t"),
        );
        let mut laid = Vec::new();
        for bytes in &new[a..new.len() - b] {
            let at = (it.out.commands.len(), it.out.chars.len());
            it.run(bytes);
            if !it.at_rest(base) || !it.out.images.is_empty() {
                return None;
            }
            laid.push(Laid {
                bytes: bytes.to_vec(),
                commands: it.out.commands.len() - at.0,
                chars: it.out.chars.len() - at.1,
            });
        }
        let out = std::mem::take(&mut it.out);
        // The kept drawings of single chunks are for a page put together from them.
        self.typing.chunks.clear();
        last.total.0 = last.total.0 + out.commands.len() - gone.0;
        last.total.1 = last.total.1 + out.chars.len() - gone.1;
        list.commands
            .splice(before.0..before.0 + gone.0, out.commands);
        chars.splice(before.1..before.1 + gone.1, out.chars);
        last.chunks.splice(old, laid);
        self.typing.last = Some(last);
        Some(())
    }
}

fn add(sum: (usize, usize), c: &Laid) -> (usize, usize) {
    (sum.0 + c.commands, sum.1 + c.chars)
}

#[cfg(test)]
#[path = "typing31_tests.rs"]
mod tests;
