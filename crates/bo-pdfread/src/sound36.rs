//! A file is only written when it opens again, and one whose last save is damaged opens as it
//! was before that save (ISO 32000-1 §7.5.6 incremental updates: every earlier state of the file
//! ends with its own `%%EOF`).
use crate::source::{Bytes, Parts};
use crate::store::{Document, Opened};
use crate::{scan_pages, PdfDocument};
use bo_text::FontManager;

/// The error for a file whose last save is damaged while an earlier state of it opens
/// ([`PdfDocument::open_earlier`]).
pub const EARLIER: &str = "the last save in this file is damaged; an earlier state can be opened";

/// Most earlier states looked at.
const MAX_STATES: usize = 64;

/// Where `%PDF-` stands (within the first 1024 bytes, as other readers accept).
pub(crate) fn header(bytes: &Bytes) -> Result<usize, String> {
    let head = bytes.window(0, 1028)?;
    let at = head.windows(5).take(1024).position(|w| w == b"%PDF-");
    at.ok_or_else(|| "not a PDF file".into())
}

/// The newest state of the file before its last one that opens with at least `pages` pages.
pub(crate) fn earlier(
    bytes: &Bytes,
    start: usize,
    password: &str,
    pages: usize,
) -> Option<(Bytes, Document)> {
    const END: &[u8] = b"%%EOF";
    let all = bytes.whole().ok()?;
    let mut end = all.windows(END.len()).rposition(|w| w == END)?;
    for _ in 0..MAX_STATES {
        end = all[..end].windows(END.len()).rposition(|w| w == END)?;
        let mut to = end + END.len();
        to += (all[to..].iter().take(2))
            .take_while(|c| matches!(c, b'\r' | b'\n'))
            .count();
        let cut = Bytes::from(all[..to].to_vec());
        let Opened::Ready(d) = Document::open_lazy(&cut, start, password) else {
            continue;
        };
        if !d.torn() && d.get_pages().len() >= pages.max(1) {
            return Some((cut, *d));
        }
    }
    None
}

impl PdfDocument {
    /// Open the state a file had before its last save, which is damaged ([`EARLIER`]). The
    /// document counts as changed, and as recovered ([`PdfDocument::recovered`]).
    pub fn open_earlier(
        bytes: Vec<u8>,
        fonts: FontManager,
        password: &str,
    ) -> Result<Self, String> {
        let mut me = Self::open_state(bytes.into(), fonts, password, true)?;
        if me.edit.recovered {
            me.mark_unsaved();
        }
        Ok(me)
    }

    /// The document is an earlier state of its file: saved over that file, it would replace
    /// what may still be of use there.
    pub fn recovered(&self) -> bool {
        self.edit.recovered
    }

    /// The document is in a file the user chose ([`PdfDocument::recovered`]).
    pub fn set_recovered(&mut self, on: bool) {
        self.edit.recovered = on;
    }

    /// Whether the file `out` opens again, with the pages the document has. Only its
    /// cross-reference data and its page tree are read.
    pub(crate) fn sound(&self, out: &Parts) -> bool {
        let bytes = Bytes::from_parts(out.clone());
        let Ok(start) = header(&bytes) else {
            return false;
        };
        let state = self.doc.encryption_state.clone();
        Document::open_known(&bytes, start, state)
            .is_some_and(|d| !d.torn() && d.get_pages().len() == self.pages.len())
    }
}

/// The document read as [`Document`] with its pages, when it has any.
pub(crate) type Scanned = (Document, (Vec<crate::PageInfo>, bool));

/// `d` with its pages.
pub(crate) fn scanned(d: Document) -> Option<Scanned> {
    let scan = scan_pages(&d);
    (!scan.0.is_empty()).then_some((d, scan))
}
