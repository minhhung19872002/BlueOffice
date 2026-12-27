//! `bo-engine` — one API over the whole core pipeline
//! (open → layout → display list → PNG/PDF).
//!
//! Hosts: `bo-wasm` (browser, inside a Web Worker), the Tauri desktop shell
//! (native) and `bo-cli`. Because every host calls this same code, web and
//! desktop produce byte-identical display lists (see ADR-0002).
#![forbid(unsafe_code)]

use bo_layout::{IncrementalLayout, LayoutCache, LayoutDocument, LayoutOptions, RevisionView};
use bo_model::change::BlockChanges;
use bo_model::{Block, Document, Paragraph, Run, RunProps, Section};
use bo_render::{build_page_list, DisplayList, PageList};
use bo_text::{outline_svg_path, FaceId, FontManager};
use serde::Serialize;
use std::cell::OnceCell;
use std::collections::BTreeMap;

mod ac_learn;
mod autoformat10;
mod block_sel;
pub mod blocks;
#[cfg(feature = "bundled-fonts")]
mod bundled;
pub mod chart_design;
pub mod chart_elements;
pub mod cite;
mod clip_document;
mod clip_picture;
pub mod collab;
pub mod collapse15;
mod controls_icon;
pub mod custom_xml;
pub mod design;
pub mod doc_bookmarks17;
mod doc_canvas;
pub mod doc_chart;
mod doc_drawing_layout;
mod doc_drawing_steps;
mod doc_group;
pub mod doc_ink;
pub mod doc_lists;
pub mod doc_objects;
mod doc_ole;
pub mod doc_picstyle;
mod doc_picture;
mod doc_points;
mod doc_preview;
pub mod doc_shapestyle;
pub mod doc_smartart;
pub mod doc_styles;
pub mod edit;
pub mod equation;
mod equation_structures;
pub mod fill;
pub mod fonts;
mod form_shading;
pub mod forms;
mod fxbake28;
pub mod gallery;
mod go_to;
pub mod gridlines;
mod guid;
mod hf_marks;
pub mod include_file;
pub mod inspect;
mod legacy_comments;
mod legacy_odp;
mod legacy_ppt;
mod legacy_slides;
mod manual_hyphen;
pub mod markup;
pub mod math_edit;
mod math_options;
pub mod media;
pub mod merge;
mod merge16;
pub mod merge_cmd;
pub mod merge_rules_view;
pub mod merge_sources;
pub mod nav;
mod notes;
mod odf_chart;
pub mod ole;
mod ole_icon;
pub mod open_setup;
mod page_layout;
pub mod pdf_export;
pub mod pdf_import;
pub mod perm;
pub mod picture_bg;
pub mod picture_tools;
mod point_edit;
pub mod print;
pub mod proof;
pub mod proof_text;
pub mod props;
mod ranges;
mod restrict;
pub mod review;
mod save_point;
pub mod security;
mod security_cmd;
pub mod sheet;
pub mod sigline;
pub use odf_chart::read_odt;
mod signed_file;
pub mod slide_compare;
pub mod slide_edit;
pub mod slide_export;
mod smart_cut;
pub mod smartart;
pub mod speech;
pub mod spell;
mod spell_typing;
pub mod story;
mod story_markup;
pub mod table_frame;
pub mod templates;
mod text_drag;
pub mod textbox;
pub mod theme_file;
mod theme_parts15;
pub mod translate;
mod ui_language;
pub mod undo_labels;
pub mod variant;
pub mod vba_view;
pub mod views;
pub mod web_formats;
pub mod word_count;

pub use bo_sheet::numfmt::{set_interface_language, set_region, set_region_paper, Region};
/// Installed OS fonts (native hosts, see [`Engine::set_system_fonts`]).
#[cfg(not(target_arch = "wasm32"))]
pub use bo_text::SystemFontIndex;
pub use collab::{CollabChange, CollabOut, TextOp};
pub use edit::{Command, EditResult};
pub use sheet::SheetEngine;
pub use slide_edit::{SlideCommand, SlideEditResult};

/// Engine errors (surfaced to JS / Tauri as strings).
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The file type cannot be opened.
    #[error("unsupported file type: {0}")]
    Unsupported(String),
    /// Reading or writing a `.docx` failed.
    #[error("cannot read document: {0}")]
    Docx(#[from] bo_docx::DocxError),
    /// Reading or writing a `.pptx` failed.
    #[error("cannot read presentation: {0}")]
    Pptx(#[from] bo_pptx::PptxError),
    /// Layout failed.
    #[error("layout failed: {0}")]
    Layout(#[from] bo_layout::LayoutError),
    /// The command needs an open document.
    #[error("no document is open")]
    NoDocument,
    /// Page (or sheet / slide) index out of range.
    #[error("page {0} out of range")]
    PageOutOfRange(usize),
    /// PDF export failed.
    #[error("PDF export failed: {0}")]
    Pdf(#[from] bo_pdf::PdfError),
    /// Spreadsheet read / write error.
    #[error("spreadsheet error: {0}")]
    Sheet(String),
    /// PNG rendering failed.
    #[error("rendering failed: {0}")]
    Raster(#[from] bo_raster::RasterError),
    /// The JSON command is malformed or does not apply.
    #[error("invalid command: {0}")]
    BadCommand(String),
    /// The file is encrypted ([MS-OFFCRYPTO]) and no password was given.
    /// Hosts match the message `password required`.
    #[error("password required")]
    PasswordRequired,
    /// Hosts match the message `wrong password`.
    #[error("wrong password")]
    WrongPassword,
    /// Encryption or decryption failed.
    #[error("encryption error: {0}")]
    Crypto(String),
    /// Reading a legacy or ODF document (`.doc`, `.odt`, …) failed.
    #[error("cannot read document: {0}")]
    Format(String),
}

/// [MS-CFB] §2.2 compound file signature.
const CFB_SIGNATURE: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Result alias.
pub type Result<T> = std::result::Result<T, EngineError>;

/// Page size in points.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct PageSize {
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
}

/// Summary returned after opening a document.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    /// File name of the document.
    pub name: String,
    /// App id of the open file: `doc` (BlueDoc) or `slide` (BlueSlide).
    pub kind: String,
    /// Number of laid-out pages (slides for BlueSlide).
    pub page_count: usize,
    /// Size of each page.
    pub pages: Vec<PageSize>,
    /// Words in the main story.
    pub word_count: usize,
    /// Words in text boxes, footnotes and endnotes, which `word_count` leaves out.
    #[serde(skip_serializing_if = "is_zero")]
    pub words_beside: usize,
    /// The file contains a VBA project or XLM macros ([MS-OVBA]); kept, never run.
    pub macros: bool,
    /// The document is saved with a password ([MS-OFFCRYPTO] Agile Encryption).
    pub protected: bool,
    /// Runs converted from TCVN3 / VNI to Unicode on open (0 = none); the
    /// conversion is the first undo step.
    pub legacy_converted: usize,
    /// Package variant (file extension: `docx`, `dotm`, `ppsx`, …) the next save
    /// produces — the opened file's unless `saveFormat` changed it (CORE-FMT-001).
    /// A legacy binary file with a VBA project saves as the macro-enabled variant.
    pub variant: Option<String>,
    /// The VBA project of the opened legacy file was signed: the signature cannot be
    /// carried into the new file type and is left out when saving.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vba_signature_dropped: bool,
    /// What the opened `.doc` or `.ppt` has and the document has not (keys of `legacy.lost`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<&'static str>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the shape serde calls
fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl DocInfo {
    /// JSON encoding for JS hosts.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// A glyph outline for the web canvas: SVG path in font units (y down).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlyphOutline {
    /// Font face id (index into the registered faces).
    pub face: u32,
    /// Glyph id within the face.
    pub glyph: u16,
    /// Font design units per em.
    pub units_per_em: u16,
    /// SVG path data in font units (y down).
    pub path: String,
}

/// Word count of the main story kept per top-level block (DocInfo after each edit).
#[derive(Default)]
struct WordCount {
    /// Words of the block and of the text boxes anchored in it.
    blocks: Vec<Vec<(usize, usize)>>,
    total: usize,
    boxes: usize,
}

impl WordCount {
    fn block(b: &Block) -> (usize, usize) {
        let one = std::slice::from_ref(b);
        (
            bo_model::write::blocks_word_count(one),
            word_count::box_words(one),
        )
    }

    /// Recount the changed blocks; everything when `changes` says so.
    fn update(&mut self, doc: &Document, changes: &BlockChanges) {
        let consistent = self.blocks.len() == doc.sections.len()
            && doc.sections.iter().enumerate().all(|(si, s)| {
                let delta = changes.section(si).map_or(0, |c| c.delta);
                self.blocks[si].len() as isize + delta == s.blocks.len() as isize
            });
        if changes.is_all() || !consistent {
            self.blocks = doc
                .sections
                .iter()
                .map(|s| s.blocks.iter().map(Self::block).collect())
                .collect();
        } else {
            for c in changes.sections() {
                let new = doc.sections[c.section].blocks[c.start..c.end]
                    .iter()
                    .map(Self::block);
                let v = &mut self.blocks[c.section];
                let e = c.old_end().min(v.len());
                v.splice(c.start.min(e)..e, new);
            }
        }
        let all = || self.blocks.iter().flatten();
        (self.total, self.boxes) = (all().map(|w| w.0).sum(), all().map(|w| w.1).sum());
    }

    /// Words beside the main story: text boxes, footnotes and endnotes.
    fn beside(&self, doc: &Document) -> usize {
        let notes = doc.footnotes.values().chain(doc.endnotes.values());
        self.boxes + notes.map(|b| word_count::all_words(b)).sum::<usize>()
    }

    /// Words of `doc` (as `Document::plain_text` counts them).
    fn get(&self, doc: &Document) -> usize {
        // A deleted paragraph mark joins two paragraphs' text: counts are not additive.
        let joined = doc.sections.iter().any(|s| {
            s.blocks
                .iter()
                .any(|b| matches!(b, Block::Paragraph(p) if p.props.mark_del.is_some()))
        });
        if joined {
            doc.plain_text().split_whitespace().count()
        } else {
            self.total
        }
    }
}

/// The engine.
#[derive(Default)]
pub struct Engine {
    fonts: FontManager,
    /// Clock fixed by the host (`set_clock_ms`), used instead of the system clock.
    clock_fixed: Option<i64>,
    /// Host's local time minus UTC in minutes (`set_utc_offset_minutes`): DATE / TIME
    /// fields show local time, revisions stay dated in UTC.
    utc_offset_min: Option<i32>,
    /// Sheets of the last print preview (CORE-PRINT-001).
    print_cache: print::PreviewCache,
    cache: LayoutCache,
    name: String,
    session: Option<bo_edit::Session>,
    /// Document as last opened/saved (`modified` flag).
    saved_doc: Option<Document>,
    /// Blocks changed since `saved_doc` (only those are compared for `modified`).
    unsaved: BlockChanges,
    /// The state being written to a file ([`Engine::begin_save`]).
    saving: Option<Box<save_point::SavePoint>>,
    save_count: u32,
    /// Layout of the open document, updated incrementally after each edit.
    layout: IncrementalLayout,
    /// Optional native instrumentation; disabled for normal editing and WebAssembly.
    #[cfg(not(target_arch = "wasm32"))]
    layout_timing_enabled: bool,
    #[cfg(not(target_arch = "wasm32"))]
    last_layout_time: Option<std::time::Duration>,
    /// Display list of each page of the open document, built when first requested.
    doc_display: Vec<OnceCell<PageList>>,
    /// The layout shows a mail-merge preview instead of the document.
    laid_out_preview: bool,
    /// View display lists draw the header's decorative art (text watermarks) faded, as
    /// the reference does on screen while the body is edited (layout round 11).
    header_fade: bool,
    /// Review › Hide Ink of BlueDoc (a view setting, not saved).
    hide_ink: bool,
    words: WordCount,
    /// Display lists of the open presentation's slides.
    display: Option<DisplayList>,
    /// Column kept across vertical caret moves.
    goal_x: Option<f32>,
    /// What the last click selected and its unit (1 character, 2 word, 3 paragraph): a drag
    /// that follows extends the selection by that unit.
    pub(crate) drag_origin: Option<(bo_edit::Selection, u8)>,
    /// Open presentation (BlueSlide); pages of `display` are its slides.
    pres: Option<bo_model::slide::Presentation>,
    /// Images referenced by slide `Image` commands (part name -> bytes).
    images: BTreeMap<String, Vec<u8>>,
    /// Pictures of the open document's SmartArt diagrams (CORE-SMART-005).
    smartart_png: smartart::SmartArtImages,
    /// Click links of each slide that an exported PDF keeps (SLIDE-ACTION-001),
    /// refreshed with the slide's display list.
    pub(crate) slide_links: Vec<Vec<([f64; 4], slide_edit::action::ExportTarget)>>,
    /// Selection and undo history of the open presentation.
    /// Boxed: its views keep a slide and the settings of the deck, and an engine is moved by value.
    slides: Box<slide_edit::SlideEditor>,
    /// How tracked changes are displayed (follows `markup.mode`).
    view: RevisionView,
    /// Review display mode and markup options (BlueDoc).
    markup: markup::MarkupOptions,
    /// Markup (change bars, balloons) of each laid-out page; empty when none is drawn.
    page_markup: Vec<bo_layout::PageMarkup>,
    /// Field codes are shown instead of field results (Alt+F9).
    field_codes: bool,
    /// Table gridlines are laid out and travel with the pages of the view.
    table_grid: bool,
    /// Merge rules without a result are marked in the view.
    show_rules: bool,
    /// Merge fields are shaded in the view (Mailings › Highlight Merge Fields).
    highlight_fields: bool,
    /// Author of new revisions and comments (kept across documents).
    author: Option<String>,
    /// Mail-merge data source and the previewed record.
    merge: Option<bo_edit::merge::MergeData>,
    merge_preview: Option<usize>,
    /// Filter, sort and exclusions of the recipient list.
    merge_opts: bo_edit::merge::recipients::RecipientOptions,
    /// Data rows of the recipient list (follows `merge` and `merge_opts`).
    merge_order: Vec<usize>,
    /// Answers to the document's ASK / FILLIN prompts.
    merge_answers: bo_edit::merge::rules::Answers,
    /// The open file has macros (warning bar; they are preserved, never executed).
    macros: bool,
    /// VBA project of the open file, read for display only (CORE-VBA-002).
    vba: Option<Box<vba_view::VbaProjectOut>>,
    /// Runs the last `ConvertLegacyText` converted (reported in [`DocInfo`]).
    pub(crate) legacy_converted: usize,
    /// Password used by `save_docx` (Agile Encryption); `None` saves unencrypted.
    save_password: Option<String>,
    /// Package variant of the open file (what the writers reproduce, CORE-FMT-001).
    file_variant: Option<variant::Variant>,
    /// Variant the next saves produce when it differs (`saveFormat`).
    save_variant: Option<variant::Variant>,
    /// VBA project of the opened legacy binary file (`.doc`, `.ppt`) rebuilt as a
    /// `vbaProject.bin`: added to saves of a macro-enabled variant.
    legacy_vba: Option<bo_binary::vba::LegacyProject>,
    /// What the opened `.doc` has and the document has not.
    lost: Vec<&'static str>,
    /// Live collaboration binding of the open document (BlueDoc).
    collab: Option<collab::DocCollab>,
    /// Live collaboration binding of the open presentation (BlueSlide).
    slide_collab: Option<slide_edit::collab::SlideCollab>,
    /// Slide clipboard (kept across decks of this engine).
    slide_clip: Option<slide_edit::clip::Clip>,
    /// Deck read by `reuseOpen`, the source of `reuseSlides` (SLIDE-ALBUM-001).
    slide_reuse: Option<Box<bo_model::slide::Presentation>>,
    /// Counts opened presentations (clipboard origin).
    deck_seq: u64,
    /// Open header/footer editor (BlueDoc).
    hf: Option<Box<story::HfEdit>>,
    /// Open footnote/endnote editor (BlueDoc).
    note: Option<Box<notes::NoteEdit>>,
    /// Open text box editor (BlueDoc).
    textbox: Option<Box<textbox::BoxEdit>>,
    /// Spelling as you type (BlueDoc).
    spell: spell::SpellState,
    /// AutoCorrect as you type (BlueDoc main text); off until a host sets options.
    autocorrect: Option<bo_edit::AutoCorrectOptions>,
    /// Package parts the document inspector drops on the next save.
    scrub: inspect::package::Scrub,
    /// Core / extended document properties as read and edited (CORE-UI-002).
    pub(crate) props: props::PropsState,
    /// Final mark, write protection, restricted editing, labels (CORE-SEC-001).
    pub(crate) sec: security::FileSecurity,
    /// The open file when it is signed.
    signed: Option<signed_file::SignedFile>,
    /// Names of the current user for editable regions (kept across documents).
    pub(crate) identity: Vec<String>,
    /// Print / web / draft layout of the view (BlueDoc).
    view_layout: views::ViewLayout,
    /// The view layout changed since the last layout (lay out everything again).
    view_changed: bool,
    /// Formatting marks travel with the page display lists of the view.
    show_marks: bool,
    /// Kinds of formatting marks shown on their own (File › Options › Display), when
    /// all of them are not (`show_marks`).
    mark_kinds: views::MarkKinds,
    /// Slide show video / GIF export in progress (BlueSlide).
    video: Option<Box<slide_edit::video::VideoSession>>,
    /// Building blocks: the user's store, the shipped library, previews (BlueDoc).
    blocks: Box<blocks::BlockState>,
    /// The caret inside an equation being edited in place (BlueDoc, CORE-MATH-010).
    math: Option<math_edit::MathCaret>,
    /// Linear equations are LaTeX, not UnicodeMath.
    math_latex: bool,
    /// Typed equations stay linear until they are converted (Equation Options).
    math_by_hand: bool,
    /// An equation just refused for in-place editing and selected (start, document version):
    /// typing right after does not replace it (ADR-0015 addendum).
    math_refused: Option<(bo_edit::Pos, u64)>,
    /// Names of the main text's undo / redo steps (BlueDoc round 8).
    undo_labels: undo_labels::UndoLabels,
    /// Typing joins one undo step across words ([`Engine::set_typing_runs`]).
    typing_runs: bool,
    /// Block (column) selection of the main text (BlueDoc round 9).
    block: Option<block_sel::BlockSel>,
    /// Further selected ranges of the main text (Ctrl+drag).
    ranges: Option<ranges::RangeSet>,
    /// A command of several steps runs: it is shared with the co-authors as a whole.
    collab_hold: bool,
    /// The last correction made as you type (AutoCorrect learns when it is undone).
    ac_last: Option<ac_learn::LastCorrection>,
    /// Smart cut and paste is switched off (BlueDoc round 10; on by default).
    smart_off: bool,
    /// The formatted lead the list item being typed starts with (round 10 AutoFormat).
    list_lead: Option<autoformat10::ListLead>,
}

impl Engine {
    /// Engine without fonts (the host adds them with [`Engine::add_font`]).
    pub fn new() -> Self {
        Self::default()
    }

    /// Engine preloaded with the fonts in `assets/fonts`.
    #[cfg(feature = "bundled-fonts")]
    pub fn with_bundled_fonts() -> Self {
        let mut e = Self::new();
        for f in bundled::FONTS {
            e.add_font(f.to_vec());
        }
        // English spelling (SCOWL en_US, assets/dictionaries); Vietnamese needs no data.
        let _ = e.load_dictionary(bundled::EN_US_AFF, bundled::EN_US_DIC);
        e
    }

    /// Register a font file; returns the number of faces added.
    pub fn add_font(&mut self, bytes: Vec<u8>) -> usize {
        let n = self.fonts.add_font(bytes).len();
        self.cache.clear();
        self.layout.reset();
        n
    }

    /// Number of loaded faces.
    pub fn face_count(&self) -> usize {
        self.fonts.len()
    }

    /// Enable or disable timing of incremental document layout for host diagnostics.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_layout_timing(&mut self, enabled: bool) {
        self.layout_timing_enabled = enabled;
        self.last_layout_time = None;
    }

    /// Consume the measured duration of the most recent incremental layout, if enabled.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_layout_time(&mut self) -> Option<std::time::Duration> {
        self.last_layout_time.take()
    }

    /// Lets documents use the installed OS fonts (desktop): a family that is not
    /// bundled loads from the index on first use, with face ids after the bundled ones.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_system_fonts(&mut self, index: bo_text::SystemFontIndex) {
        self.fonts.set_system_fonts(index);
        self.cache.clear();
        self.layout.reset();
    }

    /// Access the font manager.
    pub fn fonts(&self) -> &FontManager {
        &self.fonts
    }

    /// Open a document from bytes. The format is detected from content, then the name.
    pub fn open(&mut self, bytes: &[u8], name: &str) -> Result<DocInfo> {
        self.open_with_password(bytes, name, None)
    }

    /// Open a document, decrypting it with `password` when it is an encrypted package
    /// ([MS-OFFCRYPTO] §2.3.4.10 Agile / §2.3.4.5 Standard Encryption). Formats:
    /// `.docx`/`.docm`, `.doc` ([MS-DOC], `bo-binary`), `.odt` (ODF 1.3, `bo-odf`),
    /// `.pptx`, plain text.
    pub fn open_with_password(
        &mut self,
        bytes: &[u8],
        name: &str,
        password: Option<&str>,
    ) -> Result<DocInfo> {
        let lower = name.to_ascii_lowercase();
        let plain = decrypt_package(bytes, password)?;
        let encrypted = plain.is_some();
        let bytes = plain.as_deref().unwrap_or(bytes);
        // Flat OPC (one XML file holding the package, CORE-FMT-003) opens as the
        // package it describes; saving writes the ZIP package.
        let flat = web_formats::flat_package(bytes)?;
        let from_flat = flat.is_some();
        let bytes = flat.as_deref().unwrap_or(bytes);
        let macros = bo_binary::has_macros(bytes);
        let is_zip = bytes.starts_with(b"PK\x03\x04");
        let mut deck_lost = Vec::new();
        // Decks: `.pptx`, and `.ppt` / `.odp` converted to PresentationML.
        let deck = if is_zip && bo_pptx::is_pptx(bytes) {
            Some((
                None,
                if from_flat {
                    with_ext(name, "pptx")
                } else {
                    name.to_owned()
                },
            ))
        } else if is_zip && bo_odf::detect_mimetype(bytes).as_deref() == Some(bo_odf::MIME_ODP) {
            let d = bo_odf::read_odp_deck(bytes).map_err(|e| EngineError::Format(e.to_string()))?;
            Some((Some(legacy_slides::odp_deck(&d)), with_ext(name, "pptx")))
        } else if bytes.starts_with(CFB_SIGNATURE)
            && matches!(bo_binary::detect(bytes), Some(bo_binary::LegacyKind::Ppt))
        {
            let d = bo_binary::read_ppt(bytes).map_err(|e| EngineError::Format(e.to_string()))?;
            let spec = legacy_ppt::ppt_deck(&d);
            deck_lost = legacy_ppt::lost(&d, &spec);
            Some((Some(spec), with_ext(name, "pptx")))
        } else {
            None
        };
        if let Some((spec, deck_name)) = deck {
            match spec {
                None => {
                    self.open_pptx(bytes, &deck_name)?;
                    self.open_security(bytes);
                    self.props = props::PropsState::read(bytes);
                }
                Some(spec) => {
                    let pptx = bo_pptx::build::build_pptx(&spec)
                        .map_err(|e| EngineError::Format(e.to_string()))?;
                    let mut pres = bo_pptx::read_pptx(&pptx)?;
                    slide_edit::fit::store_missing(&mut pres, &mut self.fonts);
                    self.load_presentation(pres, &deck_name)?;
                }
            }
            self.lost = deck_lost;
            self.macros = macros;
            self.vba = vba_view::of_open_file(macros, bytes);
            if is_zip {
                self.file_variant = variant::detect(bytes).or(self.file_variant);
            } else {
                self.keep_legacy_vba(macros, bytes, variant::Variant::Pptm);
            }
            self.keep_signed(bytes);
            // An encrypted deck is saved with the same password unless changed.
            self.save_password = if encrypted {
                password.map(str::to_owned)
            } else {
                None
            };
            return self.info();
        }
        let mut lost = Vec::new();
        let doc = if is_zip && bo_odf::detect_mimetype(bytes).as_deref() == Some(bo_odf::MIME_ODT) {
            odf_chart::read_odt(bytes).map_err(|e| EngineError::Format(e.to_string()))?
        } else if is_zip {
            bo_docx::read_docx(bytes)?
        } else if bytes.starts_with(CFB_SIGNATURE) {
            match bo_binary::detect(bytes) {
                Some(bo_binary::LegacyKind::Doc) => {
                    let (d, parts) = bo_binary::read_doc_lost(bytes)
                        .map_err(|e| EngineError::Format(e.to_string()))?;
                    lost = parts.into_iter().map(bo_binary::DocLost::key).collect();
                    d
                }
                _ => return Err(EngineError::Unsupported(name.to_owned())),
            }
        } else if pdf_import::is_pdf(bytes) {
            // PDF (CORE-FMT-004): best-effort, the text of each page only.
            pdf_import::read_pdf(bytes)?
        } else if let Some(kind) = web_formats::detect(bytes, name) {
            // HTML and MHTML (CORE-FMT-003): scripts are dropped, nothing is fetched.
            web_formats::read_web_document(bytes, kind)?
        } else if lower.ends_with(".txt")
            || lower.ends_with(".md")
            || std::str::from_utf8(bytes).is_ok()
        {
            plain_text_document(&String::from_utf8_lossy(bytes))
        } else {
            return Err(EngineError::Unsupported(name.to_owned()));
        };
        // Legacy, ODF, web and Flat OPC documents are saved as .docx.
        let name = match lower.rsplit_once('.') {
            Some((_, "doc" | "odt" | "html" | "htm" | "xhtml" | "mht" | "mhtml" | "pdf")) => {
                with_ext(name, "docx")
            }
            Some((_, "xml")) if from_flat => with_ext(name, "docx"),
            _ => name.to_owned(),
        };
        self.load_file(doc, &name)?;
        self.lost = lost;
        // Pictures of signed signature lines (CORE-SIGLINE-001).
        self.register_signature_images();
        // Fields read the document properties (§17.16.5: AUTHOR, TITLE, SAVEDATE, …).
        let props = document_properties(if is_zip { bytes } else { &[] }, &name, bytes.len());
        if let Some(s) = self.session.as_mut() {
            s.set_field_env(bo_edit::fields::FieldEnv {
                vi: true,
                props,
                ..bo_edit::fields::FieldEnv::default()
            });
        }
        // Text typed in TCVN3 / VNI fonts (.docx, .odt): converted to Unicode as
        // the first undo step, reported in DocInfo (.doc converts while reading).
        if is_zip {
            self.command(edit::Command::ConvertLegacyText)?;
            self.open_security(bytes);
            self.props = props::PropsState::read(bytes);
        }
        self.macros = macros;
        self.vba = vba_view::of_open_file(macros, bytes);
        if is_zip {
            self.file_variant = variant::detect(bytes).or(self.file_variant);
        } else if bytes.starts_with(CFB_SIGNATURE) {
            self.keep_legacy_vba(macros, bytes, variant::Variant::Docm);
        }
        self.keep_signed(bytes);
        // An encrypted document is saved with the same password unless changed.
        self.save_password = if encrypted {
            password.map(str::to_owned)
        } else {
            None
        };
        self.info()
    }

    /// Keeps the package just opened when it is signed.
    fn keep_signed(&mut self, bytes: &[u8]) {
        self.signed = signed_file::SignedFile::new(bytes);
        if self.signed.is_some() {
            let out = if self.pres.is_some() {
                self.pptx_package()
            } else {
                self.docx_package()
            };
            if let Some(s) = &mut self.signed {
                s.unchanged(&out);
            }
        }
    }

    /// The next save encrypts the file with a password ([MS-OFFCRYPTO] agile encryption).
    pub fn save_password_set(&self) -> bool {
        self.save_password.is_some()
    }

    /// Password for the next `.docx` saves (`None` or empty: no encryption).
    pub fn set_save_password(&mut self, password: Option<&str>) {
        self.save_password = password.filter(|p| !p.is_empty()).map(str::to_owned);
    }

    /// Load a document read from a file: its pictures of kinds that are not drawn as they are
    /// (metafiles, TIFF, …) are converted first.
    pub fn load_file(&mut self, mut doc: Document, name: &str) -> Result<DocInfo> {
        media::convert_media(&mut doc, &mut self.fonts);
        self.load(doc, name)
    }

    /// Load an in-memory document model.
    pub fn load(&mut self, doc: Document, name: &str) -> Result<DocInfo> {
        let opts = self.options();
        self.layout.reset();
        self.release_document_caches();
        let all = BlockChanges::everything();
        let shown = views::view_document(&doc, self.view_layout);
        self.view_changed = false;
        self.layout.update(
            shown.as_ref().unwrap_or(&doc),
            &mut self.fonts,
            &mut self.cache,
            opts,
            &all,
        )?;
        self.doc_display = (0..self.layout.document().pages.len())
            .map(|_| OnceCell::new())
            .collect();
        self.laid_out_preview = false;
        self.words.update(&doc, &all);
        self.spell.tones.update(&doc, &all);
        self.name = name.to_owned();
        self.saved_doc = Some(doc.clone());
        self.unsaved = BlockChanges::default();
        self.saving = None;
        let mut session = bo_edit::Session::new(doc);
        session.take_changes();
        session.set_clip_key(&clip_key());
        if let Some(a) = &self.author {
            session.set_author(a);
        }
        // Fields: the file name until the package's properties are read (`open`).
        session.set_field_env(bo_edit::fields::FieldEnv {
            vi: true,
            props: document_properties(&[], name, 0),
            ..bo_edit::fields::FieldEnv::default()
        });
        self.session = Some(session);
        self.merge_preview = None;
        self.macros = false;
        self.vba = None;
        self.legacy_converted = 0;
        self.save_password = None;
        self.file_variant = Some(variant::Variant::Docx);
        self.legacy_vba = None;
        self.lost.clear();
        self.save_variant = None;
        self.display = None;
        self.goal_x = None;
        self.drag_origin = None;
        self.pres = None;
        self.images.clear();
        self.smartart_png.clear();
        self.hide_ink = false;
        if let Some(s) = &self.session {
            self.smartart_png.refresh(s.doc(), &mut self.fonts);
        }
        self.collab = None;
        self.slide_collab = None;
        self.hf = None;
        self.note = None;
        self.textbox = None;
        self.sec = security::FileSecurity::default();
        self.page_markup.clear();
        self.print_cache.clear();
        self.refresh_markup(&mut Vec::new());
        self.scrub = inspect::package::Scrub::default();
        self.props = props::PropsState::default();
        self.info()
    }

    /// Start a new blank document (A4, Times New Roman 13 pt).
    pub fn new_document(&mut self, name: &str) -> Result<DocInfo> {
        self.load(plain_text_document(""), name)
    }

    /// Layout options from the view settings.
    fn options(&self) -> LayoutOptions {
        // The layout keeps the switch per thread; a host may call from any of its threads.
        bo_layout::set_table_grid(self.table_grid);
        LayoutOptions {
            view: self.view,
            field_codes: self.field_codes,
            marks: self.mark_filter(),
        }
    }

    /// Markup filter of the layout: the review options, and hidden text shown while
    /// the formatting marks are (§17.3.2.41 vanish).
    pub(crate) fn mark_filter(&self) -> bo_layout::MarkFilter {
        let mut f = self.markup.filter();
        f.show_hidden = self.show_marks || self.mark_kinds.hidden;
        f
    }

    /// Review display mode and markup options.
    pub fn markup_options(&self) -> &markup::MarkupOptions {
        &self.markup
    }

    /// Update the markup options; returns whether they changed (the caller lays out
    /// again).
    pub(crate) fn set_markup(&mut self, u: markup::MarkupUpdate) -> bool {
        let changed = self.markup.apply(u);
        self.view = self.markup.layout_view();
        changed
    }

    /// Recompute the markup of every page; pages whose markup changed are added to
    /// `dirty` (the host draws them again).
    fn refresh_markup(&mut self, dirty: &mut Vec<usize>) {
        let (marks, stories) = match &self.session {
            Some(s) => {
                let revisions = s.revisions();
                (
                    self.markup.marks(&revisions, &s.comments()),
                    self.story_marks(&revisions),
                )
            }
            None => (Vec::new(), Vec::new()),
        };
        let next = if marks.is_empty() && stories.is_empty() {
            Vec::new()
        } else {
            let layout = self.layout.document();
            let balloons = marks.iter().chain(stories.iter().map(|m| &m.1));
            let style = self.markup.style(balloons);
            let mut next = match self.document() {
                Some(d) => bo_layout::page_markup_doc(d, layout, &marks, &style),
                None => bo_layout::page_markup_with(layout, &marks, &style, &[]),
            };
            self.add_story_markup(&mut next, &stories, &style);
            next
        };
        let empty = bo_layout::PageMarkup::default();
        for i in 0..self.layout.document().pages.len() {
            let a = self.page_markup.get(i).unwrap_or(&empty);
            let b = next.get(i).unwrap_or(&empty);
            if a != b && !dirty.contains(&i) {
                dirty.push(i);
            }
        }
        self.page_markup = next;
    }

    /// Markup of a page (change bars and balloons drawn beside it), if any.
    pub fn page_markup(&self, index: usize) -> Option<&bo_layout::PageMarkup> {
        self.page_markup.get(index).filter(|m| !m.is_empty())
    }

    /// How tracked changes are displayed.
    pub fn revision_view(&self) -> RevisionView {
        self.view
    }

    /// Lay out again after an edit (incrementally: only the changed blocks and the
    /// pages they affect, prompt §5.4); returns the pages whose content changed.
    fn relayout(&mut self) -> Result<Vec<usize>> {
        let opts = self.options();
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let mut changes = s.take_changes();
        let doc = s.doc();
        self.unsaved.extend(&changes);
        if let Some(p) = &mut self.saving {
            p.changes.extend(&changes);
        }
        self.words.update(doc, &changes);
        self.spell.tones.update(doc, &changes);
        // Mail-merge preview: the record's values in the merge fields (§17.16.5.35).
        let preview = match (&self.merge, self.merge_preview) {
            (Some(m), Some(r)) => Some(bo_edit::merge::rules::preview_run(
                doc,
                bo_edit::merge::rules::MergeRun {
                    data: m,
                    order: &self.merge_order,
                    answers: &self.merge_answers,
                },
                Some(r),
            )),
            _ => None,
        };
        if preview.is_some() || self.laid_out_preview || self.view_changed {
            changes = BlockChanges::everything();
        }
        self.view_changed = false;
        self.laid_out_preview = preview.is_some();
        let doc = preview.as_ref().unwrap_or(doc);
        // Web and draft layouts lay out a view copy (same blocks, other page setup).
        let shown = views::view_document(doc, self.view_layout);
        let doc = shown.as_ref().unwrap_or(doc);
        #[cfg(not(target_arch = "wasm32"))]
        let layout_started = self.layout_timing_enabled.then(std::time::Instant::now);
        let dirty = self
            .layout
            .update(doc, &mut self.fonts, &mut self.cache, opts, &changes)?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(started) = layout_started {
            self.last_layout_time = Some(started.elapsed());
        }
        let n = self.layout.document().pages.len();
        self.doc_display.truncate(n);
        self.doc_display.resize_with(n, OnceCell::new);
        for &i in &dirty {
            if let Some(c) = self.doc_display.get_mut(i) {
                *c = OnceCell::new();
            }
        }
        if let Some(s) = &self.session {
            self.smartart_png.refresh(s.doc(), &mut self.fonts);
        }
        let mut dirty = dirty;
        self.refresh_markup(&mut dirty);
        Ok(dirty)
    }

    /// The document differs from the last opened/saved one. Only blocks changed since
    /// then are compared (every other part changes through ops that mark everything).
    fn is_modified(&self) -> bool {
        if self.sec.dirty() {
            return true;
        }
        let (Some(saved), Some(s)) = (&self.saved_doc, &self.session) else {
            return self.session.is_some();
        };
        let doc = s.doc();
        let mut ch = self.unsaved.clone();
        ch.extend(s.pending_changes());
        if ch.is_empty() && !ch.parts_changed() {
            return false;
        }
        if ch.parts_changed()
            || ch.headers().is_some()
            || saved.sections.len() != doc.sections.len()
        {
            return saved != doc;
        }
        ch.sections().iter().any(|c| {
            let (a, b) = (
                &doc.sections[c.section].blocks,
                &saved.sections[c.section].blocks,
            );
            a.len() as isize != b.len() as isize + c.delta
                || a.get(c.start..c.end) != b.get(c.start..c.old_end())
        })
    }

    /// Mark the current state as saved (clears `modified`).
    pub fn mark_saved(&mut self) {
        self.saved_doc = self.session.as_ref().map(|s| s.doc().clone());
        self.unsaved = BlockChanges::default();
        self.saving = None;
        self.slides.mark_saved();
        self.sec.mark_saved();
    }

    /// Drop what the closed document left in the caches shared across documents:
    /// paragraph layouts, shaped runs and spelling results keyed by content (fields that
    /// read the clock change the keys at every open), which otherwise kept the layouts of
    /// closed documents until their size limits (CORE-PERF-001).
    fn release_document_caches(&mut self) {
        self.cache.clear();
        self.fonts.clear_caches();
        self.spell.invalidate();
    }

    /// Open a `.pptx` presentation (BlueSlide).
    pub fn open_pptx(&mut self, bytes: &[u8], name: &str) -> Result<DocInfo> {
        let pres = bo_pptx::read_pptx(bytes)?;
        self.load_presentation(pres, name)
    }

    /// Load an in-memory presentation and render every slide.
    pub fn load_presentation(
        &mut self,
        mut pres: bo_model::slide::Presentation,
        name: &str,
    ) -> Result<DocInfo> {
        self.release_document_caches();
        slide_edit::fit::grow_rows(&mut pres, &mut self.fonts);
        let mut images = BTreeMap::new();
        let mut pages = Vec::with_capacity(pres.slides.len());
        for i in 0..pres.slides.len() {
            pages.push(bo_pptx::render_slide(
                &pres,
                i,
                &mut self.fonts,
                &mut images,
            )?);
        }
        self.name = name.to_owned();
        self.session = None;
        self.saved_doc = None;
        self.saving = None;
        self.goal_x = None;
        self.drag_origin = None;
        self.layout.reset();
        self.doc_display.clear();
        self.page_markup.clear();
        self.print_cache.clear();
        self.smartart_png.clear();
        self.hide_ink = false;
        self.hf = None;
        self.note = None;
        self.textbox = None;
        self.display = Some(DisplayList { pages });
        self.pres = Some(pres);
        self.refresh_slide_links(None);
        self.images = images;
        *self.slides = slide_edit::SlideEditor::default();
        self.macros = false;
        self.vba = None;
        self.file_variant = Some(variant::Variant::Pptx);
        self.legacy_vba = None;
        self.lost.clear();
        self.save_variant = None;
        self.deck_seq += 1;
        self.collab = None;
        self.slide_collab = None;
        self.macros = false;
        self.vba = None;
        self.save_password = None;
        self.scrub = inspect::package::Scrub::default();
        self.props = props::PropsState::default();
        self.sec = security::FileSecurity::default();
        self.info()
    }

    /// Re-render one slide after the presentation model was edited.
    pub fn refresh_slide(&mut self, index: usize) -> Result<&PageList> {
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        let page = slide_edit::master::render_page(
            pres,
            (self.slides.in_master_view(), self.slides.hide_ink),
            index,
            &mut self.fonts,
            &mut self.images,
        )?;
        self.refresh_slide_links(Some(index));
        let display = self.display.as_mut().ok_or(EngineError::NoDocument)?;
        let slot = display
            .pages
            .get_mut(index)
            .ok_or(EngineError::PageOutOfRange(index))?;
        *slot = page;
        Ok(slot)
    }

    /// The open presentation.
    pub fn presentation(&self) -> Option<&bo_model::slide::Presentation> {
        self.pres.as_ref()
    }

    /// Mutable access to the open presentation (call [`Engine::refresh_slide`] afterwards).
    pub fn presentation_mut(&mut self) -> Option<&mut bo_model::slide::Presentation> {
        self.pres.as_mut()
    }

    /// Number of slides (0 when no presentation is open).
    pub fn slide_count(&self) -> usize {
        self.pres.as_ref().map_or(0, |p| p.slides.len())
    }

    /// Display list of a slide.
    pub fn slide(&self, index: usize) -> Result<&PageList> {
        if self.pres.is_none() {
            return Err(EngineError::NoDocument);
        }
        self.page(index)
    }

    /// Display list of a slide as JSON.
    pub fn slide_json(&self, index: usize) -> Result<String> {
        Ok(self.slide(index)?.to_json())
    }

    /// Thumbnail display list of a slide scaled to `width` points, as JSON.
    pub fn slide_thumbnail_json(&mut self, index: usize, width: f32) -> Result<String> {
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        let page = if self.slides.in_master_view() {
            let p = slide_edit::master::render_page(
                pres,
                (true, false),
                index,
                &mut self.fonts,
                &mut self.images,
            )?;
            slide_edit::master::scaled(p, width)
        } else {
            bo_pptx::render_thumbnail(pres, index, &mut self.fonts, &mut self.images, width)?
        };
        Ok(page.to_json())
    }

    /// Speaker notes text of a slide.
    pub fn slide_notes(&self, index: usize) -> Result<String> {
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        let s = pres
            .slides
            .get(index)
            .ok_or(EngineError::PageOutOfRange(index))?;
        Ok(s.notes
            .as_ref()
            .map(bo_model::slide::Notes::text)
            .unwrap_or_default())
    }

    /// Bytes of an image referenced by an `Image` command.
    pub fn image_bytes(&self, id: &str) -> Option<&[u8]> {
        self.media(id)
    }

    /// Save the open presentation as `.pptx`, encrypted with the save password
    /// when one is set ([MS-OFFCRYPTO] §2.3.4.10 Agile Encryption).
    pub fn save_pptx(&self) -> Result<Vec<u8>> {
        self.save_pptx_with(&std::collections::BTreeMap::new())
    }

    /// [`Engine::save_pptx`] with the targets of external slide relationships replaced
    /// (old → new) in the saved copy only.
    pub(crate) fn save_pptx_with(
        &self,
        links: &std::collections::BTreeMap<String, String>,
    ) -> Result<Vec<u8>> {
        let bytes = self.pptx_package_with(links)?;
        match &self.save_password {
            Some(pw) => {
                bo_crypto::encrypt(&bytes, pw).map_err(|e| EngineError::Crypto(e.to_string()))
            }
            None => Ok(bytes),
        }
    }

    /// The `.pptx` package of the open presentation, not encrypted.
    pub(crate) fn pptx_package(&self) -> Result<Vec<u8>> {
        self.pptx_package_with(&std::collections::BTreeMap::new())
    }

    fn pptx_package_with(
        &self,
        links: &std::collections::BTreeMap<String, String>,
    ) -> Result<Vec<u8>> {
        let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
        // While the master view is open the deck's slides are set aside.
        let mut assembled = slide_edit::master::assemble(pres, &self.slides)
            .or_else(|| slide_edit::page_master::assemble(pres, &self.slides));
        // The folded sections of the slide pane.
        if let Some(extra) = self
            .slides
            .collapsed
            .as_ref()
            .and_then(|c| slide_edit::sections::saved_extra(&pres.extra, c))
        {
            assembled.get_or_insert_with(|| pres.clone()).extra = extra;
        }
        if !links.is_empty() {
            let p = assembled.get_or_insert_with(|| pres.clone());
            for r in p.slides.iter_mut().flat_map(|s| &mut s.info.rels) {
                if let Some(to) = links.get(&r.target).filter(|_| r.external) {
                    r.target.clone_from(to);
                }
            }
        }
        let bytes = bo_pptx::write_pptx(assembled.as_ref().unwrap_or(pres))?;
        let bytes = self.apply_variant(bytes)?;
        let bytes = self.props.apply(bytes)?;
        let bytes = inspect::package::scrub(&bytes, &self.scrub)?;
        signed_file::settle(self.sec.apply(bytes)?, self.signed.as_ref())
    }

    /// Image sources for backends: the document's media parts, then slide images.
    fn image_source(&self) -> impl bo_render::ImageSource + '_ {
        static EMPTY: std::sync::OnceLock<bo_render::Media> = std::sync::OnceLock::new();
        let media = self
            .document()
            .map_or_else(|| EMPTY.get_or_init(bo_render::Media::new), |d| &d.media);
        DocImages(&self.smartart_png, media, &self.images)
    }

    /// Summary of the open document.
    pub fn info(&self) -> Result<DocInfo> {
        let (kind, words, pages): (&str, usize, Vec<PageSize>) = match (self.document(), &self.pres)
        {
            (Some(doc), _) => (
                "doc",
                self.words.get(doc),
                self.layout
                    .document()
                    .pages
                    .iter()
                    .map(|p| PageSize {
                        width: p.width,
                        height: p.height,
                    })
                    .collect(),
            ),
            (None, Some(p)) => (
                "slide",
                presentation_words(p),
                self.display
                    .as_ref()
                    .ok_or(EngineError::NoDocument)?
                    .pages
                    .iter()
                    .map(|p| PageSize {
                        width: p.width,
                        height: p.height,
                    })
                    .collect(),
            ),
            (None, None) => return Err(EngineError::NoDocument),
        };
        Ok(DocInfo {
            name: self.name.clone(),
            kind: kind.into(),
            page_count: pages.len(),
            pages,
            word_count: words,
            words_beside: self.document().map_or(0, |d| self.words.beside(d)),
            macros: self.macros,
            protected: self.save_password.is_some(),
            legacy_converted: self.legacy_converted,
            variant: self
                .save_variant
                .or(self.file_variant)
                .map(|v| v.ext().to_owned()),
            vba_signature_dropped: self
                .legacy_vba
                .as_ref()
                .is_some_and(|p| p.signature_dropped),
            lost: self.lost.clone(),
        })
    }

    /// What the opened `.doc` has and the document has not: names under `legacy.lost`.
    pub fn lost(&self) -> &[&'static str] {
        &self.lost
    }

    /// The open document model.
    pub fn document(&self) -> Option<&Document> {
        self.session.as_ref().map(bo_edit::Session::doc)
    }

    /// The editing session of the open document.
    pub fn session(&self) -> Option<&bo_edit::Session> {
        self.session.as_ref()
    }

    /// AutoCorrect settings supplied by the host, or `None` before configuration.
    pub fn autocorrect_options(&self) -> Option<&bo_edit::AutoCorrectOptions> {
        self.autocorrect.as_ref()
    }

    /// The caret is inside an equation being edited in place (CORE-MATH-010).
    pub fn math_active(&self) -> bool {
        self.math.is_some()
    }

    /// An equation is selected or the caret is in one (the Equation tab shows).
    pub fn equation_selected(&self) -> bool {
        self.math.is_some()
            || self
                .session
                .as_ref()
                .is_some_and(|s| s.selected_equation().is_some())
    }

    /// The current layout.
    pub fn layout(&self) -> Option<&LayoutDocument> {
        self.session.as_ref().map(|_| self.layout.document())
    }

    /// How the last layout update was done (full or incremental).
    pub fn last_layout_update(&self) -> bo_layout::UpdateKind {
        self.layout.last_update()
    }

    /// Let the incremental layout stop once page breaks re-synchronise (default), or
    /// make it re-paginate to the end of the document (worst-case benchmarks).
    pub fn set_layout_resync(&mut self, enabled: bool) {
        self.layout.set_resync(enabled);
    }

    /// Display list of a page (built from the layout when first requested after a change).
    pub fn page(&self, index: usize) -> Result<&PageList> {
        if self.session.is_none() {
            return self
                .display
                .as_ref()
                .ok_or(EngineError::NoDocument)?
                .pages
                .get(index)
                .ok_or(EngineError::PageOutOfRange(index));
        }
        let page = self
            .layout
            .document()
            .pages
            .get(index)
            .ok_or(EngineError::PageOutOfRange(index))?;
        let cell = self
            .doc_display
            .get(index)
            .ok_or(EngineError::PageOutOfRange(index))?;
        Ok(cell.get_or_init(|| {
            let faded = self.header_fade.then(|| faded_header_art(page)).flatten();
            let mut list = build_page_list(faded.as_ref().unwrap_or(page), &self.fonts);
            // Charts are drawn as vectors (CORE-CHART-007 in BlueDoc).
            self.smartart_png.vectorize(&mut list, self.hide_ink);
            list
        }))
    }

    /// Fade the header's text watermarks in view display lists (BlueDoc native, while the
    /// body is edited); printing and export are unaffected. Returns whether it changed
    /// (the host draws the pages again).
    pub fn set_view_header_fade(&mut self, on: bool) -> bool {
        if self.header_fade == on {
            return false;
        }
        self.header_fade = on;
        for c in &mut self.doc_display {
            c.take();
        }
        true
    }

    /// Display list of the whole open document or presentation.
    fn display_list(&self) -> Result<std::borrow::Cow<'_, DisplayList>> {
        if self.session.is_none() {
            return Ok(std::borrow::Cow::Borrowed(
                self.display.as_ref().ok_or(EngineError::NoDocument)?,
            ));
        }
        let pages = (0..self.layout.document().pages.len())
            .map(|i| self.page(i).cloned())
            .collect::<Result<Vec<_>>>()?;
        Ok(std::borrow::Cow::Owned(DisplayList { pages }))
    }

    /// Display list of a page as JSON (the bridge format for JS hosts).
    pub fn page_json(&self, index: usize) -> Result<String> {
        // The markup travels with the page for the view only (printing and PDF export
        // use the display list alone).
        #[derive(serde::Serialize)]
        struct WithMarkup<'a> {
            #[serde(flatten)]
            page: &'a PageList,
            #[serde(skip_serializing_if = "Option::is_none")]
            markup: Option<&'a bo_layout::PageMarkup>,
            /// Formatting marks (¶ · →) when shown (view only).
            #[serde(skip_serializing_if = "Vec::is_empty")]
            marks: Vec<views::FormatMark>,
            /// Gridlines of borderless cell edges, `[x1, y1, x2, y2]` (view only).
            #[serde(skip_serializing_if = "Vec::is_empty")]
            grid: Vec<[f32; 4]>,
            /// Shaded merge fields, `[x, y, w, h]` (view only).
            #[serde(skip_serializing_if = "Vec::is_empty")]
            fields: Vec<[f32; 4]>,
            /// Merge rules that show nothing in the text (view only).
            #[serde(skip_serializing_if = "Vec::is_empty")]
            rules: Vec<merge_rules_view::RuleMark>,
        }
        let page = self.page(index)?;
        let markup = self.session.as_ref().and(self.page_markup(index));
        let marks = if self.show_marks || self.mark_kinds.any() {
            self.formatting_marks(index)
        } else {
            Vec::new()
        };
        let grid = if self.table_grid {
            self.table_gridlines(index)
        } else {
            Vec::new()
        };
        let fields = if self.highlight_fields {
            self.merge_field_rects(index)
        } else {
            Vec::new()
        };
        let rules = self.merge_rule_marks(index);
        if markup.is_none()
            && marks.is_empty()
            && grid.is_empty()
            && fields.is_empty()
            && rules.is_empty()
        {
            return Ok(page.to_json());
        }
        Ok(serde_json::to_string(&WithMarkup {
            page,
            markup,
            marks,
            grid,
            fields,
            rules,
        })
        .unwrap_or_default())
    }

    /// Glyph outlines for the canvas renderer.
    pub fn glyph_outlines(&self, face: u32, glyphs: &[u16]) -> Vec<GlyphOutline> {
        if face as usize >= self.fonts.len() {
            return Vec::new();
        }
        let id = FaceId(face);
        let upem = self.fonts.info(id).units_per_em;
        glyphs
            .iter()
            .map(|&g| GlyphOutline {
                face,
                glyph: g,
                units_per_em: upem,
                path: outline_svg_path(&self.fonts.outline(id, g)),
            })
            .collect()
    }

    /// JSON variant of [`Engine::glyph_outlines`].
    pub fn glyph_outlines_json(&self, face: u32, glyphs: &[u16]) -> String {
        serde_json::to_string(&self.glyph_outlines(face, glyphs)).unwrap_or_else(|_| "[]".into())
    }

    /// Export the whole document as PDF.
    pub fn export_pdf(&self) -> Result<Vec<u8>> {
        let display = self.display_list()?;
        let display = display.as_ref();
        let title = self
            .name
            .rsplit_once('.')
            .map_or(self.name.clone(), |(b, _)| b.to_owned());
        // A deck keeps its hyperlinks as link annotations (SLIDE-ACTION-001).
        let opts = bo_pdf::PdfOptions {
            links: if self.pres.is_some() {
                self.slide_pdf_links(display.pages.len())
            } else {
                Vec::new()
            },
            ..bo_pdf::PdfOptions::default()
        };
        Ok(bo_pdf::write_pdf_with_options(
            display,
            &self.fonts,
            &bo_pdf::PdfMeta { title: Some(title) },
            &self.image_source(),
            &opts,
        )?)
    }

    /// Render one page to PNG at `scale` pixels per point.
    pub fn render_png(&self, index: usize, scale: f32) -> Result<Vec<u8>> {
        Ok(bo_raster::render_page_png_with(
            self.page(index)?,
            &self.fonts,
            scale,
            &self.image_source(),
        )?)
    }

    /// Bytes of a document media part or slide image referenced by an `image` display command.
    pub fn media(&self, name: &str) -> Option<&[u8]> {
        // A SmartArt part is shown as its picture.
        self.smartart_png
            .get(name)
            .or_else(|| {
                self.document()
                    .and_then(|d| d.media.get(name))
                    .map(|b| b.as_slice())
            })
            .or_else(|| self.images.get(name).map(Vec::as_slice))
            // Slide media parts (video / audio clips played by the hosts).
            .or_else(|| self.pres.as_ref().and_then(|p| p.part_data(name)))
    }

    /// Keep a picture the interface draws through the backends (a preview such as the
    /// background removal's), under an id starting with `/ui/`; it is not part of the
    /// document and is never saved.
    pub fn set_ui_image(&mut self, id: &str, bytes: Vec<u8>) {
        if id.starts_with("/ui/") {
            self.images.insert(id.to_owned(), bytes);
        }
    }

    /// Forget a picture kept by [`Engine::set_ui_image`].
    pub fn remove_ui_image(&mut self, id: &str) {
        if id.starts_with("/ui/") {
            self.images.remove(id);
        }
    }

    /// Bytes of a media part or of a derived picture id (`media#fx:…`: the picture
    /// with its colour adjustments applied, PNG; CORE-PIC-001).
    pub fn media_resolved(&self, name: &str) -> Option<std::borrow::Cow<'_, [u8]>> {
        if let Some(b) = self.media(name) {
            return Some(std::borrow::Cow::Borrowed(b));
        }
        let (base, _) = bo_model::picture::split_fx_id(name)?;
        bo_raster::picfx::derive_id_png(self.media(base)?, name).map(std::borrow::Cow::Owned)
    }

    /// Set the mail-merge data source (CSV or XLSX); returns the number of records.
    pub fn set_merge_data(&mut self, bytes: &[u8], name: &str) -> Result<usize> {
        let d = merge::read_data(bytes, name)?;
        let n = d.rows.len();
        self.set_merge_source(d);
        Ok(n)
    }

    /// Serialize the open document as `.docx` (lossless for unchanged parts, ADR-0005),
    /// encrypted with the save password when one is set ([MS-OFFCRYPTO] §2.3.4.10).
    pub fn save_docx(&self) -> Result<Vec<u8>> {
        // Hosts call `mark_saved` once the bytes are stored.
        let bytes = self.docx_package()?;
        match &self.save_password {
            Some(pw) => {
                bo_crypto::encrypt(&bytes, pw).map_err(|e| EngineError::Crypto(e.to_string()))
            }
            None => Ok(bytes),
        }
    }

    /// The `.docx` package of the open document, not encrypted.
    pub(crate) fn docx_package(&self) -> Result<Vec<u8>> {
        let doc = self.document().ok_or(EngineError::NoDocument)?;
        // §17.15.1.89 trackRevisions follows the session's track-changes mode.
        let tracked = self
            .session
            .as_ref()
            .map(bo_edit::Session::doc_with_track_setting);
        let doc = tracked.as_deref().unwrap_or(doc);
        // Round 28: copies drawn with baked picture effects, as the reference saves them.
        let baked = crate::fxbake28::with_copies(doc);
        let doc = baked.as_ref().unwrap_or(doc);
        let bytes = bo_docx::write_docx(doc)?;
        let bytes = self.apply_variant(bytes)?;
        let bytes = self.props.apply(bytes)?;
        // Inspector removals of package parts (comment parts only once the comments are gone).
        let mut scrub = self.scrub.clone();
        scrub.comments &= doc.comments.is_empty();
        let bytes = inspect::package::scrub(&bytes, &scrub)?;
        signed_file::settle(self.sec.apply(bytes)?, self.signed.as_ref())
    }
}

impl Engine {
    /// Choose the package variant of the next saves by file extension (`docx`, `dotx`,
    /// `docm`, `dotm` for documents; `pptx`, `pptm`, `potx`, `potm`, `ppsx`, `ppsm` for
    /// presentations). Saving to a macro-free variant drops the VBA project
    /// ([`variant::convert`]); the document name takes the new extension. Errors when
    /// the extension is not a variant of the open file's type.
    pub fn set_save_format(&mut self, ext: &str) -> Result<()> {
        let app = if self.pres.is_some() {
            "slide"
        } else if self.session.is_some() {
            "doc"
        } else {
            return Err(EngineError::NoDocument);
        };
        let v = variant::Variant::from_ext(ext)
            .filter(|v| v.app() == app)
            .ok_or_else(|| EngineError::Unsupported(ext.to_owned()))?;
        self.save_variant = (Some(v) != self.file_variant).then_some(v);
        if !self.name.is_empty() {
            self.name = with_ext(&self.name, v.ext());
        }
        Ok(())
    }

    /// A legacy binary file (`.doc`, `.ppt`) with a VBA project: keep the project,
    /// rebuilt as a `vbaProject.bin`, and save as the macro-enabled variant `enabled`
    /// by default (the name takes its extension).
    fn keep_legacy_vba(&mut self, macros: bool, bytes: &[u8], enabled: variant::Variant) {
        self.legacy_vba = None;
        if !macros {
            return;
        }
        if let Ok(Some(p)) = bo_binary::vba::legacy_project_bin(bytes) {
            self.legacy_vba = Some(p);
            self.file_variant = Some(enabled);
            self.save_variant = None;
            if !self.name.is_empty() {
                self.name = with_ext(&self.name, enabled.ext());
            }
        }
    }

    /// Writer output re-typed as the chosen variant (CORE-FMT-001).
    fn apply_variant(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        // A project from a legacy file: the writer's package has none; add it to a
        // macro-enabled target, then re-type the package as the target.
        if let Some(p) = &self.legacy_vba {
            if let Some(v) = self.save_variant.or(self.file_variant) {
                let bytes = if v.macros() {
                    variant::attach_vba(&bytes, &p.bin)?
                } else {
                    bytes
                };
                return Ok(variant::convert(&bytes, v)?.bytes);
            }
        }
        match self.save_variant {
            Some(v) if Some(v) != self.file_variant => Ok(variant::convert(&bytes, v)?.bytes),
            _ => Ok(bytes),
        }
    }
}

/// A random key for the copies made in a document that is opened (`Session::set_clip_key`).
fn clip_key() -> String {
    static OPENED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut b = [0u8; 16];
    if bo_crypto::os_random(&mut b).is_err() {
        // Different at least among the documents of this process.
        let n = OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return format!("n{n}");
    }
    format!("{:032x}", u128::from_be_bytes(b))
}

/// `name` with its extension replaced by `ext`.
fn with_ext(name: &str, ext: &str) -> String {
    format!("{}.{ext}", name.rsplit_once('.').map_or(name, |(b, _)| b))
}

/// Decrypts an encrypted OOXML package ([MS-OFFCRYPTO] §2.3.4.10 Agile /
/// §2.3.4.5 Standard Encryption, a CFB with `EncryptionInfo` + `EncryptedPackage`).
/// `Ok(None)` for files that are not encrypted.
pub(crate) fn decrypt_package(bytes: &[u8], password: Option<&str>) -> Result<Option<Vec<u8>>> {
    if !(bytes.starts_with(CFB_SIGNATURE) && bo_crypto::is_encrypted(bytes)) {
        return Ok(None);
    }
    let pw = password
        .filter(|p| !p.is_empty())
        .ok_or(EngineError::PasswordRequired)?;
    bo_crypto::decrypt(bytes, pw)
        .map(Some)
        .map_err(|e| match e {
            bo_crypto::CryptoError::WrongPassword
            | bo_crypto::CryptoError::IntegrityCheckFailed => EngineError::WrongPassword,
            other => EngineError::Crypto(other.to_string()),
        })
}

/// Words in all text bodies of all slides.
fn presentation_words(p: &bo_model::slide::Presentation) -> usize {
    let mut n = 0;
    for s in &p.slides {
        bo_pptx::visit(&s.data.shapes, &mut |node| {
            if let bo_model::slide::ShapeNode::Shape(sh) = node {
                if let Some(t) = &sh.text {
                    n += t.text().split_whitespace().count();
                }
            }
        });
    }
    n
}

/// Build a document from plain text: one paragraph per line, default page setup.
pub fn plain_text_document(text: &str) -> Document {
    let mut blocks: Vec<Block> = text
        .lines()
        .map(|l| {
            Block::Paragraph(Paragraph::new(
                bo_model::ParaProps::default(),
                if l.is_empty() {
                    vec![]
                } else {
                    vec![Run::text(l, RunProps::default())]
                },
            ))
        })
        .collect();
    if blocks.is_empty() {
        blocks.push(Block::Paragraph(Paragraph::default()));
    }
    Document {
        sections: vec![Section::new(blocks)],

        default_run: RunProps {
            font: Some("Times New Roman".into()),
            size: Some(bo_model::HalfPoints(26)),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A word-processing document read from `.docx`, `.odt` or `.doc` bytes (for comparing).
pub(crate) fn word_document(bytes: &[u8], name: &str) -> Result<Document> {
    let is_zip = bytes.starts_with(b"PK");
    if is_zip && bo_odf::detect_mimetype(bytes).as_deref() == Some(bo_odf::MIME_ODT) {
        return odf_chart::read_odt(bytes).map_err(|e| EngineError::Format(e.to_string()));
    }
    if is_zip {
        return Ok(bo_docx::read_docx(bytes)?);
    }
    if bytes.starts_with(CFB_SIGNATURE)
        && matches!(bo_binary::detect(bytes), Some(bo_binary::LegacyKind::Doc))
    {
        return bo_binary::read_doc(bytes).map_err(|e| EngineError::Format(e.to_string()));
    }
    Err(EngineError::Unsupported(name.to_owned()))
}

/// Text of the first element `local` (any prefix) of a small XML part, entities decoded.
fn element_text(xml: &str, local: &str) -> Option<String> {
    let mut at = 0;
    while let Some(k) = xml[at..].find('<') {
        let start = at + k + 1;
        let end = start + xml[start..].find('>')?;
        let tag = &xml[start..end];
        let name = tag.split_whitespace().next().unwrap_or("");
        let bare = name.rsplit(':').next().unwrap_or(name);
        if bare == local && !tag.starts_with('/') && !tag.ends_with('/') {
            let close = xml[end + 1..].find("</")? + end + 1;
            let v = &xml[end + 1..close];
            return Some(
                v.replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&apos;", "'")
                    .replace("&amp;", "&"),
            );
        }
        at = end + 1;
    }
    None
}

/// Document properties for fields: core (§ OPC Part 2, docProps/core.xml) and extended
/// (docProps/app.xml) properties by lower-case field name, plus the file name and size.
pub(crate) fn document_properties(
    bytes: &[u8],
    name: &str,
    size: usize,
) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    out.insert(
        "filename".to_owned(),
        name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned(),
    );
    out.insert("filepath".to_owned(), name.to_owned());
    out.insert("filesize".to_owned(), size.to_string());
    let Ok(pkg) = bo_opc::Package::read_parts(bytes, &bo_opc::Limits::default(), |n| {
        n.to_ascii_lowercase().starts_with("/docprops/")
    }) else {
        return out;
    };
    let text = |part: &str| {
        pkg.part(part)
            .map(|p| String::from_utf8_lossy(&p.data).into_owned())
            .unwrap_or_default()
    };
    let core = text("/docProps/core.xml");
    for (tag, key) in [
        ("title", "title"),
        ("subject", "subject"),
        ("creator", "author"),
        ("keywords", "keywords"),
        ("description", "comments"),
        ("lastModifiedBy", "lastsavedby"),
        ("revision", "revnum"),
        ("created", "createdate"),
        ("modified", "savedate"),
        ("lastPrinted", "printdate"),
        ("category", "category"),
    ] {
        if let Some(v) = element_text(&core, tag).filter(|v| !v.trim().is_empty()) {
            out.insert(key.to_owned(), v.trim().to_owned());
        }
    }
    let app = text("/docProps/app.xml");
    for (tag, key) in [
        ("Template", "template"),
        ("TotalTime", "edittime"),
        ("Company", "company"),
        ("Manager", "manager"),
    ] {
        if let Some(v) = element_text(&app, tag).filter(|v| !v.trim().is_empty()) {
            out.insert(key.to_owned(), v.trim().to_owned());
        }
    }
    out
}

/// Image sources of the open document: SmartArt pictures, media parts, then slide images.
struct DocImages<'a>(
    &'a smartart::SmartArtImages,
    &'a bo_render::Media,
    &'a BTreeMap<String, Vec<u8>>,
);

impl bo_render::ImageSource for DocImages<'_> {
    fn image(&self, id: &str) -> Option<&[u8]> {
        self.0
            .get(id)
            .or_else(|| self.1.image(id))
            .or_else(|| self.2.image(id))
    }
}

/// The bundled English spelling dictionary (`.aff`, `.dic`) of native builds.
#[must_use]
pub fn bundled_dictionary() -> Option<(&'static [u8], &'static [u8])> {
    #[cfg(feature = "bundled-fonts")]
    {
        Some((bundled::EN_US_AFF, bundled::EN_US_DIC))
    }
    #[cfg(not(feature = "bundled-fonts"))]
    {
        None
    }
}

/// Screen fade of the header's text watermarks (layout round 11): the reference draws a
/// 50 % silver watermark as #EEEEEE on screen (its PDF: silver at 50 %, #E0E0E0), the
/// header veil of the view (white at 120 / 255) applied to the watermark alone. `None`
/// when the page has none.
fn faded_header_art(page: &bo_layout::Page) -> Option<bo_layout::Page> {
    let header_art = |it: &bo_layout::PageItem| {
        matches!(
            it,
            bo_layout::PageItem::Shape {
                source: bo_layout::LineSource::TextBox { para, .. },
                alpha,
                ..
            } if *para == bo_layout::LineSource::NO_PARA && *alpha < 1.0
        )
    };
    if !page.items.iter().any(header_art) {
        return None;
    }
    let mut p = page.clone();
    for it in &mut p.items {
        if header_art(it) {
            if let bo_layout::PageItem::Shape { alpha, .. } = it {
                *alpha *= 1.0 - 120.0 / 255.0;
            }
        }
    }
    Some(p)
}

#[cfg(test)]
mod header_fade_tests {
    use bo_layout::{Layer, LineSource, Page, PageDecor, PageItem};

    fn art(para: u32, alpha: f32) -> PageItem {
        PageItem::Shape {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            paths: Vec::new(),
            source: LineSource::TextBox {
                para,
                at: 0,
                sub: 0,
            },
            layer: Layer::Back,
            alpha,
            z: 0,
        }
    }

    /// Layout round 11: a header watermark (50 % silver) is drawn with the header veil on
    /// screen; body shapes and opaque header shapes keep their opacity.
    #[test]
    fn header_watermark_fades_on_screen_only() {
        let page = Page {
            width: 100.0,
            height: 100.0,
            lines: Vec::new(),
            items: vec![
                art(LineSource::NO_PARA, 0.5),
                art(3, 0.5),
                art(LineSource::NO_PARA, 1.0),
            ],
            number: 1,
            section: 0,
            decor: PageDecor::default(),
        };
        let Some(faded) = super::faded_header_art(&page) else {
            panic!("no fade");
        };
        let a: Vec<f32> = faded
            .items
            .iter()
            .filter_map(|i| match i {
                PageItem::Shape { alpha, .. } => Some(*alpha),
                _ => None,
            })
            .collect();
        assert!((a[0] - 0.5 * (1.0 - 120.0 / 255.0)).abs() < 1e-6, "{a:?}");
        assert!(
            (a[1] - 0.5).abs() < 1e-6 && (a[2] - 1.0).abs() < 1e-6,
            "{a:?}"
        );
        let body_only = Page {
            items: vec![art(3, 0.5)],
            ..page
        };
        assert!(super::faded_header_art(&body_only).is_none());
    }
}

#[cfg(test)]
mod typing_perf_tests;

#[cfg(test)]
mod size_tests {
    use super::*;

    /// An engine is made and moved by value; unoptimised code copies it at every step of
    /// starting a thread, which filled a 2 MiB stack at 67 KB.
    #[test]
    fn an_engine_is_small_to_move() {
        let e = Engine::new();
        let mut sizes = [
            ("fonts", size_of_val(&e.fonts)),
            ("clock_fixed", size_of_val(&e.clock_fixed)),
            ("utc_offset_min", size_of_val(&e.utc_offset_min)),
            ("print_cache", size_of_val(&e.print_cache)),
            ("cache", size_of_val(&e.cache)),
            ("name", size_of_val(&e.name)),
            ("session", size_of_val(&e.session)),
            ("saved_doc", size_of_val(&e.saved_doc)),
            ("unsaved", size_of_val(&e.unsaved)),
            ("layout", size_of_val(&e.layout)),
            ("doc_display", size_of_val(&e.doc_display)),
            ("laid_out_preview", size_of_val(&e.laid_out_preview)),
            ("header_fade", size_of_val(&e.header_fade)),
            ("hide_ink", size_of_val(&e.hide_ink)),
            ("words", size_of_val(&e.words)),
            ("display", size_of_val(&e.display)),
            ("goal_x", size_of_val(&e.goal_x)),
            ("drag_origin", size_of_val(&e.drag_origin)),
            ("pres", size_of_val(&e.pres)),
            ("images", size_of_val(&e.images)),
            ("smartart_png", size_of_val(&e.smartart_png)),
            ("slide_links", size_of_val(&e.slide_links)),
            ("slides", size_of_val(&e.slides)),
            ("view", size_of_val(&e.view)),
            ("markup", size_of_val(&e.markup)),
            ("page_markup", size_of_val(&e.page_markup)),
            ("field_codes", size_of_val(&e.field_codes)),
            ("table_grid", size_of_val(&e.table_grid)),
            ("show_rules", size_of_val(&e.show_rules)),
            ("highlight_fields", size_of_val(&e.highlight_fields)),
            ("author", size_of_val(&e.author)),
            ("merge", size_of_val(&e.merge)),
            ("merge_preview", size_of_val(&e.merge_preview)),
            ("merge_opts", size_of_val(&e.merge_opts)),
            ("merge_order", size_of_val(&e.merge_order)),
            ("merge_answers", size_of_val(&e.merge_answers)),
            ("macros", size_of_val(&e.macros)),
            ("vba", size_of_val(&e.vba)),
            ("legacy_converted", size_of_val(&e.legacy_converted)),
            ("save_password", size_of_val(&e.save_password)),
            ("file_variant", size_of_val(&e.file_variant)),
            ("save_variant", size_of_val(&e.save_variant)),
            ("legacy_vba", size_of_val(&e.legacy_vba)),
            ("lost", size_of_val(&e.lost)),
            ("collab", size_of_val(&e.collab)),
            ("slide_collab", size_of_val(&e.slide_collab)),
            ("slide_clip", size_of_val(&e.slide_clip)),
            ("slide_reuse", size_of_val(&e.slide_reuse)),
            ("deck_seq", size_of_val(&e.deck_seq)),
            ("hf", size_of_val(&e.hf)),
            ("note", size_of_val(&e.note)),
            ("textbox", size_of_val(&e.textbox)),
            ("spell", size_of_val(&e.spell)),
            ("autocorrect", size_of_val(&e.autocorrect)),
            ("scrub", size_of_val(&e.scrub)),
            ("props", size_of_val(&e.props)),
            ("sec", size_of_val(&e.sec)),
            ("identity", size_of_val(&e.identity)),
            ("view_layout", size_of_val(&e.view_layout)),
            ("view_changed", size_of_val(&e.view_changed)),
            ("show_marks", size_of_val(&e.show_marks)),
            ("mark_kinds", size_of_val(&e.mark_kinds)),
            ("video", size_of_val(&e.video)),
            ("blocks", size_of_val(&e.blocks)),
            ("math", size_of_val(&e.math)),
            ("math_refused", size_of_val(&e.math_refused)),
            ("undo_labels", size_of_val(&e.undo_labels)),
            ("typing_runs", size_of_val(&e.typing_runs)),
            ("block", size_of_val(&e.block)),
            ("ranges", size_of_val(&e.ranges)),
            ("collab_hold", size_of_val(&e.collab_hold)),
            ("ac_last", size_of_val(&e.ac_last)),
            ("smart_off", size_of_val(&e.smart_off)),
            ("list_lead", size_of_val(&e.list_lead)),
        ];
        sizes.sort_unstable_by_key(|s| std::cmp::Reverse(s.1));
        let all = size_of::<Engine>();
        println!("engine {all}: {:?}", &sizes[..12]);
        assert!(all <= 16 << 10, "{all} bytes: {:?}", &sizes[..8]);
    }
}
