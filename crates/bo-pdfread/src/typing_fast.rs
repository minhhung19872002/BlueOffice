//! BlueEditor typing in a paragraph: while a block edit runs, the page content is the edit's
//! prefix (the page with the paragraph's runs neutralised, wrapped in `q … Q`) plus one text
//! object for the paragraph. The prefix's drawing is kept, so each keystroke interprets only
//! the paragraph again instead of the whole page (same display list: the prefix leaves the
//! graphics state as it found it, which is checked).
//!
//! Round 12 (BlueEditor, resumed): the paragraph is written one balanced chunk per line;
//! the drawing of each line chunk is kept too, so a key on a 500-line paragraph interprets
//! only the lines whose bytes changed.
use crate::interp::{Out, M};
use crate::RenderOptions;
use std::collections::HashMap;
use std::ops::Range;

/// A kept line chunk's drawing: display commands and characters.
#[derive(Clone)]
pub(crate) struct ChunkDrawing {
    pub commands: Vec<bo_render::Command>,
    pub chars: Vec<crate::TextChar>,
}

/// The prefix of the block edit in progress and its drawing.
#[derive(Default)]
pub(crate) struct TypingCache {
    page: usize,
    prefix: Option<Vec<u8>>,
    /// Drawing of the prefix with the options, page matrix and hidden-layer count it used.
    pub drawn: Option<(RenderOptions, M, usize, Out)>,
    /// The paragraph after the prefix: its length and its line chunks (byte ranges).
    tail: Option<(usize, Vec<Range<usize>>)>,
    /// Drawings of line chunks by their bytes (made with the settings of `drawn`).
    pub chunks: HashMap<Vec<u8>, ChunkDrawing>,
    /// Parts of the last drawing of the page, to change it in place (`typing31`), and how
    /// many were noted.
    pub(crate) last: Option<crate::typing31::LastDrawing>,
    pub(crate) serial: u64,
}

impl TypingCache {
    /// A block edit of page `page` wrote `prefix` plus its paragraph.
    pub(crate) fn note(&mut self, page: usize, prefix: &[u8]) {
        if self.page == page && self.prefix.as_deref() == Some(prefix) {
            return;
        }
        self.page = page;
        self.prefix = Some(prefix.to_vec());
        self.drawn = None;
        self.last = None;
        self.chunks.clear();
    }

    /// The paragraph written after the prefix: `len` bytes in line chunks `ranges`.
    pub(crate) fn note_tail(&mut self, len: usize, ranges: Vec<Range<usize>>) {
        self.tail = Some((len, ranges));
    }

    /// Line chunks of `rest` (the content after the prefix) when it is the paragraph last
    /// written.
    pub(crate) fn tail_chunks(&self, rest: &[u8]) -> Option<&[Range<usize>]> {
        // The page's content streams follow it (each ends with a line feed).
        let (len, ranges) = self.tail.as_ref()?;
        (*len <= rest.len() && ranges.iter().all(|r| r.end <= *len)).then_some(ranges.as_slice())
    }

    /// The block edit ended.
    pub(crate) fn clear(&mut self) {
        *self = Self {
            serial: self.serial,
            ..Self::default()
        };
    }

    /// Length of the prefix when `content` of page `index` is the prefix followed by more.
    pub(crate) fn split(&self, index: usize, content: &[u8]) -> Option<usize> {
        let p = self.prefix.as_ref()?;
        (self.page == index && content.len() > p.len() && content.starts_with(p)).then_some(p.len())
    }

    /// Whether the kept drawing was made with these settings.
    pub(crate) fn fresh(&self, opts: RenderOptions, base: M, hidden: usize) -> bool {
        matches!(&self.drawn, Some((o, b, h, _)) if *o == opts && *b == base && *h == hidden)
    }

    /// A copy of the kept drawing to append the paragraph to.
    pub(crate) fn drawing(&self) -> Option<Out> {
        self.drawn.as_ref().map(|d| Out {
            commands: d.3.commands.clone(),
            images: d.3.images.clone(),
            sharp_to: d.3.sharp_to,
            cut: d.3.cut,
            chars: d.3.chars.clone(),
            tags: d.3.tags.clone(),
            artifacts: d.3.artifacts.clone(),
            objects: None,
        })
    }
}
