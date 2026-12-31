//! PDF reading for BlueReader (and later BlueEditor): pages become `bo_render::PageList`
//! display lists, drawn by the same GPU page bitmaps as the other BlueOffice apps.
//!
//! Coverage (ISO 32000-1): cross-reference tables and streams, object streams and files
//! encrypted with an empty user password (through `lopdf`); the page tree with inherited
//! attributes, MediaBox / CropBox / Rotate, page labels, outlines and link annotations;
//! content streams with paths, clipping, colour spaces, images, shadings, Form XObjects,
//! optional content and constant transparency; simple, composite and Type 3 fonts with
//! embedded TrueType / OpenType / CFF / Type 1 programs; annotation appearance streams;
//! text with positions for search, selection and copy; markup annotations written back as an
//! incremental update.
#![forbid(unsafe_code)]
// Nested helpers next to their only caller; PostScript and PDF operator tables.
#![allow(clippy::items_after_statements, clippy::match_same_arms)]

mod annot;
mod annot_arrange;
mod annot_caret;
mod annot_draw;
mod annot_edit;
mod annot_image;
mod annot_look18;
mod annot_paste;
mod annot_popup;
mod annot_rotate;
mod arrange;
mod articles25;
mod autotag20;
#[cfg(test)]
mod autotag20_tests;
mod bookmarks27;
mod ccitt_enc;
mod check18;
mod clip31;
mod cmap;
mod cmyk;
mod codecs;
mod color;
mod comments24;
mod crossrefs35;
mod crypt;
mod design;
mod deskew30;
mod docprops12;
mod edit;
mod embedded_index30;
mod encoding;
#[allow(clippy::unreadable_literal, clippy::large_const_arrays)]
mod encoding_data;
mod evenodd;
mod exchange;
mod exchange_data;
mod extract;
mod extractmarks31;
mod fallback;
mod field_detect;
mod field_props;
mod fields12;
mod fill31;
mod filled31;
mod filters;
mod font;
mod font_subset;
mod fontsub12;
mod forms;
mod forms11;
mod function;
mod image;
mod import37;
mod interp;
mod layers36;
mod layout20;
mod lexer;
mod links_edit;
mod marks20;
mod markup;
mod markup31;
mod media_edit;
mod mesh;
mod navdata;
mod note16;
mod objects;
mod ocr39;
mod openaction;
mod optimize;
mod optimize10;
mod outline27;
mod pagerefs27;
mod pages_edit;
mod pages_marks;
mod pagetags20;
mod paragraph;
mod paragraph_push;
mod pdfa24;
mod place33;
mod places39;
mod prefetch28;
#[cfg(test)]
mod prefetch28_tests;
mod preflight20;
#[cfg(test)]
mod preflight20_tests;
mod print40;
mod pubkey36;
mod repair;
mod rules41;
mod sanitize;
mod security10;
mod sfnt;
mod shapes11;
mod sigappear;
mod sizes41;
mod sound36;
mod source;
mod stamps12;
mod store;
mod stroke_outline;
mod tags18;
mod tape14;
mod templates;
mod text;
mod text_ops;
mod textbox_annot;
mod transitions;
mod type1;
mod typing31;
mod typing_fast;
mod viewer;
mod widget_look15;
pub use embedded_index30::{EmbeddedIndex, IndexState};
pub use widget_look15::{Typed, TypedLine};
#[cfg(test)]
mod widget_look15_tests;
mod widget_tint16;
mod worn40;
mod write;
mod xfa;
mod xreflist31;

pub use annot::{Annot, AnnotKind, NewAnnot};
pub use annot_draw::{
    measure_label, measure_label_in, path_length, polygon_area, MeasureUnit, Shape, StampKind,
    Style as DrawStyle,
};
pub use annot_edit::CommentThread;
pub use annot_look18::{LineStyle, ShapeLook};
pub use annot_popup::PopupNote;
pub use annot_rotate::rotated_shape;
pub use arrange::{flip_about, rotation_about};
pub use articles25::Article;
pub use check18::{Finding, Profile, Verdict};
pub use note16::{note_icon_content, NOTE_ICONS, NOTE_ICONS_DRAWN};
pub use pdfa24::Archive24;
pub use tags18::{tag_page, TagNode, TagSpan};

pub use crossrefs35::{RefGroup, REF_MARK};
pub use design::{NewField, NewFieldKind, PageMarks};
pub use docprops12::{InitialView, PrintPresets, PAGE_LAYOUTS, PAGE_MODES, ZOOMS};
pub use edit::{Cipher, Permissions, Rights, SaveOptions};
pub use exchange::replies31::review38::{published_by, Received};
pub use exchange::SummaryLabels;
pub use exchange_data::ImportReport;
pub use extract::ExtractedImage;
pub use field_props::{
    format_example, format_scripts, FieldAction, FieldActionKind, FieldCalc, FieldFormat,
    FieldProps, FieldValidate, CALC_OPS, DATE_FORMATS, FIELD_FONTS, TRIGGERS,
};
pub use fields12::FieldClip;
pub use fill31::{FillError, FillTraits, Pressed, TypingRule};
pub use forms::{FieldKind, FormField};
pub use forms11::{
    calc_text, parse_simple_calculate, typed_outline, typed_outline_in, typed_width, Calculation,
    SignatureInk,
};
pub use image::Image;
pub use import37::{Anchor, LayerImport, LayerTo};
pub use layers36::{LayerInfo, LayerStates};
pub use links_edit::{find_web_addresses, FoundLink};
pub use markup::{Markup, MarkupKind};
pub use media_edit::ShapeKind;
pub use navdata::{Attachment, CommentState, LayerRow};
pub use objects::redact34::{Leftover, Redacted};
pub use objects::{image_size, text_lines, NewImage, ObjectKind, PageObject, TextLine};
pub use ocr39::{GreyPage, OcrLine, OcrOutput, OcrWord, Suspect};
pub use openaction::OpenFit;
pub use optimize::{JpegEncoder, OptimizeOptions, OptimizeReport};
pub use optimize10::{
    CleanUp, ColorCompression, Discard, Downsample, EmbeddedFont, MonoCompression, Optimize10,
    Report10, Resample, AUDIT_KINDS,
};
pub use pagerefs27::portfolio29::{ContentsLine, FolioFile, FolioFolder, FolioView};
pub use pages_edit::{LabelRange, LabelStyle};
pub use pagetags20::{PageTags, TagItem, BLOCK_TAGS};
pub use paragraph::{
    text_blocks, Align, BlockEdit, BlockState, RunStyle, StyleChange, StyledText, TextBlock,
};
pub use paragraph_push::PushMode;
pub use place33::PagePlace;
pub use print40::{Imposition, SheetItem};
pub use pubkey36::{certificate_password, certificate_secret, Secret};
pub use rules41::RuledLines;
pub use sanitize::{ButtonAction, HiddenCounts, HiddenData};
pub use security10::SecurityInfo;
pub use shapes11::ShapeStyle;
pub use sigappear::{picture_rgb, signature_appearance, SignatureLook};
use sound36::scanned;
pub use sound36::EARLIER;
#[cfg(not(target_arch = "wasm32"))]
pub use source::FileSource;
pub use source::{Parts, Source, LARGE_FILE};
pub use stamps12::StampLook;
pub use tape14::TapeLine;
pub use templates::EmbeddedFile;
pub use text::{ReadOrder, TextLayer};
pub use textbox_annot::TextBoxLook;
pub use transitions::{Transition, TransitionDirection, TransitionKind};
pub use viewer::{DocInfo, FontInfo};
pub use xfa::XfaKind;

use crate::source::Bytes;
use crate::store::Document;
use bo_render::{PageList, Rgba};
use bo_text::FontManager;
use interp::{mul, Interp, Shared, M};
pub use lopdf::ObjectId;
use lopdf::{Dictionary, Object};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Options of one page rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderOptions {
    /// Draw every glyph as an outline path (when the text engine refused a font).
    pub text_as_paths: bool,
    /// Thinnest stroke in points (one device pixel at the zoom the page is drawn at).
    pub min_line: f32,
    /// Draw annotations (comments, form fields).
    pub annotations: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            text_as_paths: false,
            min_line: 0.5,
            annotations: true,
        }
    }
}

/// Drawing choices beyond [`RenderOptions`] (a separate type so that its literals stay valid).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RenderExtra {
    /// Colour of every shown text, filled or stroked (alpha kept): BlueReader's Night Mode
    /// greys all text, outlined text included.
    pub text_color: Option<Rgba>,
    /// Simulate overprinting (§8.7.4.5, ExtGState `/OP` `/op`): an overprinting CMYK or spot
    /// colour multiplies with what is below instead of knocking it out.
    pub overprint: bool,
    /// Drawn for printing: annotations print only with their Print flag (§12.5.3 Table 165)
    /// and `print_what` chooses the parts of the page.
    pub printing: bool,
    /// Parts of the page drawn (the print dialog's Print What).
    pub print_what: PrintWhat,
    /// On screen: annotations with the NoZoom flag (§12.5.3 Table 165, bit 4; sticky notes)
    /// keep a fixed size, their rectangle scaled by this about its top left corner (the viewer
    /// passes the inverse of its zoom); 0 draws them at their rectangle.
    pub no_zoom: f32,
    /// On screen: form field widgets get this background under their appearance (a viewer's
    /// Highlight Fields, BlueReader round 11); `None` draws them as they are.
    pub field_tint: Option<Rgba>,
    /// The background of fields that have to be filled in, when it is another one.
    pub required_tint: Option<Rgba>,
    /// The widget drawn without a background: the check box with the keyboard
    /// ([`FormField::widget_number`], round 31).
    pub plain_widget: Option<(u32, u16)>,
    /// Device pixels per point the page is drawn at: large pictures come no larger than they
    /// are shown ([`Page::sharp_to`]). 0 gives them at full size, a negative number leaves
    /// them out (for the text of the page).
    pub picture_scale: f32,
    /// Leave the text out of the drawing; [`Page::chars`] still has it.
    pub no_text: bool,
}

/// Parts of a page printed (the reference reader's Print What choices).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PrintWhat {
    /// Page content and every annotation.
    #[default]
    DocumentAndMarkups,
    /// Page content and form fields, no comments.
    Document,
    /// Page content, form fields and stamps.
    DocumentAndStamps,
    /// Form fields only.
    FormFields,
    /// Annotations only (no page content).
    Annotations,
}

impl PrintWhat {
    /// Whether the page's content stream is drawn.
    fn content(self) -> bool {
        !matches!(self, Self::FormFields | Self::Annotations)
    }

    /// Whether an annotation of `subtype` is drawn.
    fn annotation(self, subtype: &[u8]) -> bool {
        match self {
            Self::DocumentAndMarkups | Self::Annotations => true,
            Self::Document | Self::FormFields => subtype == b"Widget",
            Self::DocumentAndStamps => matches!(subtype, b"Widget" | b"Stamp"),
        }
    }
}

/// A shown character with its box in page points (origin top-left, y down).
#[derive(Debug, Clone, PartialEq)]
pub struct TextChar {
    /// Unicode text (may be several characters for ligatures, or empty).
    pub text: String,
    /// Box: left, top, right, bottom.
    pub rect: [f32; 4],
    /// Baseline origin.
    pub origin: [f32; 2],
    /// Text direction (one em along the baseline).
    pub dir: [f32; 2],
    /// Font size on the page.
    pub size: f32,
    /// The layer that hides it: its optional content group (§8.11), while it is off.
    pub veil: Option<ObjectId>,
    /// Its font and colour.
    pub look: Option<Arc<CharLook>>,
}

/// Font and colour of shown characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharLook {
    /// Font family as the file names it (subset tag and style removed).
    pub family: Arc<str>,
    /// Bold face.
    pub bold: bool,
    /// Italic face.
    pub italic: bool,
    /// Fill colour.
    pub color: [u8; 3],
    /// Not painted (§9.3.6, text rendering modes 3 and 7): the text behind a scanned page.
    pub hidden: bool,
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    /// A page of this document, optionally a vertical position on it (points from the top).
    Page {
        /// Page index.
        index: usize,
        /// Top of the destination in page points.
        top: Option<f32>,
    },
    /// An external address.
    Uri(String),
}

/// A link area on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Left, top, right, bottom in page points.
    pub rect: [f32; 4],
    /// Destination.
    pub target: LinkTarget,
}

/// A rendered page.
pub struct Page {
    /// Display list in page points.
    pub list: PageList,
    /// Pictures referenced by the list's `Image` commands.
    pub images: HashMap<String, Arc<Image>>,
    /// Device pixels per point up to which `images` are good, when some were made smaller
    /// ([`RenderExtra::picture_scale`]): drawn larger, the page has to be rendered again.
    pub sharp_to: Option<f32>,
    /// The page took too long to draw: something of it is missing.
    pub cut: bool,
    /// Shown characters in content order.
    pub chars: Vec<TextChar>,
    /// Link areas.
    pub links: Vec<Link>,
    /// Runs of `chars` in identified marked content (tagged PDF).
    pub tags: Vec<TagSpan>,
    /// Runs of `chars` marked as artifacts: page numbers, running heads.
    pub artifacts: Vec<(usize, usize)>,
}

/// Size and labels of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageInfo {
    /// Width in points after rotation.
    pub width: f32,
    /// Height in points after rotation.
    pub height: f32,
    /// Page rotation in degrees (0, 90, 180, 270).
    pub rotate: u16,
    /// Page label (`/PageLabels`), or the page number.
    pub label: String,
    id: ObjectId,
    /// Crop box in user space: x0, y0, x1, y1.
    crop: [f32; 4],
}

/// An outline (bookmark) entry.
#[derive(Debug, Clone, Default)]
pub struct OutlineItem {
    /// Title.
    pub title: String,
    /// Destination page and position.
    pub target: Option<LinkTarget>,
    /// Shown expanded.
    pub open: bool,
    /// Child entries.
    pub children: Vec<OutlineItem>,
    /// Colour of the title (`/C`), black without one.
    pub color: Option<[f32; 3]>,
    /// Title in bold (`/F` bit 2).
    pub bold: bool,
    /// Title in italics (`/F` bit 1).
    pub italic: bool,
    /// The object the entry was read from; `None` for a new one.
    pub id: Option<ObjectId>,
}

/// An open PDF document.
pub struct PdfDocument {
    doc: Document,
    bytes: Bytes,
    pages: Vec<PageInfo>,
    fonts: FontManager,
    font_cache: font::FontCache,
    images: interp::ImageCache,
    hidden: HashSet<ObjectId>,
    /// Drawing kept while BlueEditor types into a paragraph (`typing_fast`).
    typing: typing_fast::TypingCache,
    /// Objects added or changed since opening (written by an incremental save).
    changed: Vec<ObjectId>,
    /// The document has `/PageLabels`.
    labelled: bool,
    /// Undo / redo and page tree edits (BlueEditor).
    edit: edit::EditState,
    /// Whether the file with this key has a signature (`has_signature`).
    signed39: std::cell::Cell<Option<((usize, usize), bool)>>,
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |(_, o)| o)
}

/// An attribute of a page, inherited from its ancestors (§7.7.3.4).
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut d = page;
    for _ in 0..32 {
        if let Ok(v) = d.get(key) {
            return Some(resolve(doc, v));
        }
        d = resolve(doc, d.get(b"Parent").ok()?).as_dict().ok()?;
    }
    None
}

fn rect_of(doc: &Document, o: Option<&Object>) -> Option<[f32; 4]> {
    let a = o?.as_array().ok()?;
    let v: Vec<f32> = a
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    let [x0, y0, x1, y1] = <[f32; 4]>::try_from(v.as_slice()).ok()?;
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return None;
    }
    let r = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    (r[2] - r[0] >= 1.0 && r[3] - r[1] >= 1.0).then_some(r)
}

/// Decode a PDF text string (§7.9.2.2): UTF-16BE with BOM, UTF-8 with BOM or PDFDocEncoding.
pub(crate) fn text_string(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = rest
            .chunks(2)
            .map(|c| u16::from(c[0]) << 8 | u16::from(c.get(1).copied().unwrap_or(0)))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = b.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    b.iter()
        .map(|&c| match c {
            0x80..=0x9f | 0xad => {
                // PDFDocEncoding specials (Annex D.3) that differ from Latin-1.
                const SPECIAL: [char; 32] = [
                    '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘',
                    '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž',
                    '\u{fffd}',
                ];
                if c == 0xad {
                    '\u{ad}'
                } else {
                    SPECIAL[usize::from(c - 0x80)]
                }
            }
            c => char::from(c),
        })
        .collect()
}

fn roman(mut n: u32, upper: bool) -> String {
    const T: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in T {
        while n >= v && s.len() < 64 {
            s.push_str(r);
            n -= v;
        }
    }
    if upper {
        s.to_uppercase()
    } else {
        s
    }
}

fn letters(n: u32, upper: bool) -> String {
    if n == 0 {
        return String::new();
    }
    let c = char::from(b'a' + ((n - 1) % 26) as u8);
    let s: String = std::iter::repeat_n(c, ((n - 1) / 26 + 1).min(64) as usize).collect();
    if upper {
        s.to_uppercase()
    } else {
        s
    }
}

/// Visit the dictionaries of a name or number tree (§7.9.6, §7.9.7) from `root` in their order,
/// each object once: damaged trees contain themselves. `visit` says whether to go on.
pub(crate) fn each_node<'a>(
    doc: &'a Document,
    root: Option<&'a Dictionary>,
    visit: &mut dyn FnMut(&'a Dictionary) -> bool,
) {
    let mut seen = HashSet::new();
    let mut stack: Vec<&'a Dictionary> = root.into_iter().collect();
    while let Some(node) = stack.pop() {
        if !visit(node) {
            return;
        }
        let kids = node.get(b"Kids").ok().map(|o| resolve(doc, o));
        let Some(kids) = kids.and_then(|o| o.as_array().ok()) else {
            continue;
        };
        for k in kids.iter().rev() {
            if k.as_reference().is_ok_and(|id| !seen.insert(id)) {
                continue;
            }
            if let Ok(d) = resolve(doc, k).as_dict() {
                stack.push(d);
            }
        }
    }
}

/// The root of `/PageLabels`.
pub(crate) fn page_label_tree(doc: &Document) -> Option<&Dictionary> {
    let labels = doc.catalog().ok()?.get(b"PageLabels").ok()?;
    resolve(doc, labels).as_dict().ok()
}

/// Longest page label prefix shown (bytes).
const MAX_PREFIX: usize = 512;

/// Page labels from the `/PageLabels` number tree (§12.4.2).
fn page_labels(doc: &Document, count: usize) -> Vec<String> {
    let mut ranges: Vec<(usize, Dictionary)> = Vec::new();
    each_node(doc, page_label_tree(doc), &mut |node| {
        if let Some(nums) = node
            .get(b"Nums")
            .ok()
            .and_then(|o| resolve(doc, o).as_array().ok())
        {
            for pair in nums.chunks(2) {
                if let [k, v] = pair {
                    if let (Ok(k), Ok(d)) = (resolve(doc, k).as_i64(), resolve(doc, v).as_dict()) {
                        ranges.push((k.max(0) as usize, d.clone()));
                    }
                }
            }
        }
        true
    });
    ranges.sort_by_key(|r| r.0);
    (0..count)
        .map(|i| {
            let past = ranges.partition_point(|r| r.0 <= i);
            let Some((start, d)) = past.checked_sub(1).and_then(|k| ranges.get(k)) else {
                return (i + 1).to_string();
            };
            let first = d
                .get(b"St")
                .ok()
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(1)
                .clamp(1, i64::from(u32::MAX)) as u32;
            let n = first.saturating_add((i - start) as u32);
            let prefix = d
                .get(b"P")
                .ok()
                .and_then(|o| resolve(doc, o).as_str().ok())
                .map(|b| text_string(&b[..b.len().min(MAX_PREFIX)]))
                .unwrap_or_default();
            let num = match d.get(b"S").ok().and_then(|o| o.as_name().ok()) {
                Some(b"D") => n.to_string(),
                Some(b"R") => roman(n, true),
                Some(b"r") => roman(n, false),
                Some(b"A") => letters(n, true),
                Some(b"a") => letters(n, false),
                _ => String::new(),
            };
            format!("{prefix}{num}")
        })
        .collect()
}

/// Base matrix of a page: user space to page points (y down, rotation applied).
fn page_matrix(crop: [f32; 4], rotate: u16) -> M {
    let (w, h) = (crop[2] - crop[0], crop[3] - crop[1]);
    let flip = [1.0, 0.0, 0.0, -1.0, -crop[0], crop[3]];
    let rot = match rotate {
        90 => [0.0, 1.0, -1.0, 0.0, h, 0.0],
        180 => [-1.0, 0.0, 0.0, -1.0, w, h],
        270 => [0.0, -1.0, 1.0, 0.0, 0.0, w],
        _ => interp::IDENTITY,
    };
    mul(flip, rot)
}

#[cfg(feature = "bundled-fonts")]
mod bundled {
    macro_rules! font {
        ($f:literal) => {
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/fonts/",
                $f
            ))
            .as_slice()
        };
    }
    /// Substitutes of Times, Helvetica and Courier (metric-compatible, OFL / Apache-2.0).
    /// Liberation Mono is only here: the other applications number their faces by
    /// `assets/fonts/manifest.json`, which leaves it out.
    pub(crate) const FONTS: &[&[u8]] = &[
        font!("Tinos-Regular.ttf"),
        font!("Tinos-Bold.ttf"),
        font!("Tinos-Italic.ttf"),
        font!("Tinos-BoldItalic.ttf"),
        font!("LiberationSans-Regular.ttf"),
        font!("LiberationSans-Bold.ttf"),
        font!("LiberationSans-Italic.ttf"),
        font!("LiberationSans-BoldItalic.ttf"),
        font!("LiberationMono-Regular.ttf"),
        font!("LiberationMono-Bold.ttf"),
        font!("LiberationMono-Italic.ttf"),
        font!("LiberationMono-BoldItalic.ttf"),
    ];
}

/// Finds the installed fonts, called once when the first document needs them.
#[cfg(not(target_arch = "wasm32"))]
type InstalledFonts = fn() -> bo_text::SystemFontIndex;
#[cfg(not(target_arch = "wasm32"))]
static INSTALLED: std::sync::OnceLock<InstalledFonts> = std::sync::OnceLock::new();

/// Let every document opened with [`standard_fonts`] use the installed fonts too (desktop
/// hosts): also those an application makes itself, such as a help page or a combined file.
#[cfg(not(target_arch = "wasm32"))]
pub fn use_installed_fonts(find: InstalledFonts) {
    let _ = INSTALLED.set(find);
}

/// A font manager with the bundled substitutes for the standard fonts, and the installed
/// fonts after [`use_installed_fonts`].
#[cfg(feature = "bundled-fonts")]
pub fn standard_fonts() -> FontManager {
    let mut m = FontManager::new();
    for f in bundled::FONTS {
        m.add_font(f.to_vec());
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(find) = INSTALLED.get() {
        static INDEX: std::sync::OnceLock<bo_text::SystemFontIndex> = std::sync::OnceLock::new();
        m.set_system_fonts(INDEX.get_or_init(*find).clone());
    }
    m
}

/// The error for a protected file opened without a password.
const LOCKED: &str = "the document is protected by a password";

/// A file read by [`PdfDocument::read`].
struct Read {
    doc: Document,
    /// The file, or its repaired copy.
    bytes: Bytes,
    pages: Vec<PageInfo>,
    labelled: bool,
    repaired: bool,
    /// A state before the last save.
    earlier: bool,
}

/// Every object of the PDF file `bytes`, which needs no password.
pub(crate) fn whole_document(bytes: &[u8]) -> Result<Document, String> {
    let mut doc = PdfDocument::read(bytes.to_vec().into(), "", false)?.doc;
    // Written to by the callers: the on-demand reader goes.
    let _ = &mut *doc;
    Ok(doc)
}

impl PdfDocument {
    /// Open a PDF from its bytes. `fonts` holds the faces that stand in for fonts that are not
    /// embedded (see [`standard_fonts`]); embedded fonts are added to it as pages render.
    pub fn open(bytes: Vec<u8>, fonts: FontManager) -> Result<Self, String> {
        Self::open_with_password(bytes, fonts, "")
    }

    /// Whether `bytes` are a PDF that needs a password to open.
    pub fn needs_password(bytes: &[u8]) -> bool {
        let start = bytes.windows(5).take(1024).position(|w| w == b"%PDF-");
        let encrypted = || bytes.windows(8).any(|w| w == b"/Encrypt");
        start.is_some_and(|s| {
            if !encrypted() {
                return false;
            }
            match store::Document::open_lazy(&bytes.to_vec().into(), s, "") {
                store::Opened::Ready(_) => return false,
                store::Opened::Locked => return true,
                store::Opened::Whole => {}
            }
            // A protected file, opened with a password that is not empty.
            crypt::load(&bytes[s..], "").is_err_and(|e| e == crypt::WRONG)
        })
    }

    /// Open a PDF encrypted with a user or owner `password` (the standard security handler,
    /// ISO 32000-1 §7.6.3–7.6.4; an empty password opens unprotected files). The document keeps
    /// its security handler: it is encrypted again with the same key when saved.
    pub fn open_with_password(
        bytes: Vec<u8>,
        fonts: FontManager,
        password: &str,
    ) -> Result<Self, String> {
        Self::open_bytes(bytes.into(), fonts, password)
    }

    /// Open a PDF whose bytes are read by position: only what is shown is read. A save, signing
    /// and the check of a signature read all of it, a piece at a time.
    pub fn open_source(
        source: Box<dyn Source>,
        fonts: FontManager,
        password: &str,
    ) -> Result<Self, String> {
        let bytes = Bytes::from_source(source).ok_or("the file is too large")?;
        Self::open_bytes(bytes, fonts, password)
    }

    /// Open the file at `path`: a large one ([`LARGE_FILE`]) stays on disk and is read in
    /// pieces when `in_place` (not for drives that can go away meanwhile).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_file(
        path: &std::path::Path,
        fonts: FontManager,
        password: &str,
        in_place: bool,
    ) -> Result<Self, String> {
        let large = |m: std::fs::Metadata| m.len() >= LARGE_FILE;
        if in_place && std::fs::metadata(path).is_ok_and(large) {
            // Another program is writing it: read as it is now, as smaller files are.
            if let Ok(f) = FileSource::open(path) {
                return Self::open_source(Box::new(f), fonts, password);
            }
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::open_with_password(bytes, fonts, password)
    }

    pub(crate) fn open_bytes(
        bytes: Bytes,
        fonts: FontManager,
        password: &str,
    ) -> Result<Self, String> {
        Self::open_state(bytes, fonts, password, false)
    }

    /// `earlier`: when the last save is damaged, the state before it instead of an error.
    fn open_state(
        bytes: Bytes,
        fonts: FontManager,
        password: &str,
        earlier: bool,
    ) -> Result<Self, String> {
        let Read {
            doc,
            bytes,
            pages,
            labelled,
            repaired,
            earlier,
        } = Self::read(bytes, password, earlier)?;
        if pages.is_empty() {
            return Err("the document has no pages".into());
        }
        let hidden = hidden_groups(&doc);
        let mut me = Self {
            doc,
            bytes,
            pages,
            fonts,
            font_cache: font::FontCache::default(),
            images: interp::ImageCache::default(),
            hidden,
            typing: typing_fast::TypingCache::default(),
            changed: Vec::new(),
            labelled,
            // An update appended to a damaged file would point at its damaged table: the next
            // save writes the whole file.
            edit: edit::EditState::whole_file(repaired),
            signed39: std::cell::Cell::new(None),
        };
        me.edit.recovered = earlier;
        me.hold_rights(password);
        Ok(me)
    }

    /// The objects and pages of a file, read on demand where its cross-reference information
    /// allows, through a rebuilt table otherwise.
    fn read(mut bytes: Bytes, password: &str, earlier: bool) -> Result<Read, String> {
        let start = sound36::header(&bytes)?;
        // Read objects on demand when the cross-reference information allows (store.rs);
        // damaged files load in full as before.
        let lazy = match store::Document::open_lazy(&bytes, start, password) {
            store::Opened::Ready(d) => Some(*d),
            store::Opened::Locked if password.is_empty() => return Err(LOCKED.into()),
            store::Opened::Locked => return Err(crypt::WRONG.into()),
            store::Opened::Whole => None,
        };
        let torn = lazy.as_ref().is_some_and(store::Document::torn);
        let mut found = lazy.and_then(scanned);
        if torn {
            // The last save took objects away that are still in the file.
            let pages = found.as_ref().map_or(0, |f| f.1 .0.len());
            if let Some(was) = Self::read_earlier(&bytes, start, password, pages, earlier)? {
                return Ok(was);
            }
        }
        let mut repaired = false;
        // What follows is for damaged files, which are read in full.
        if found.is_none() && bytes.whole()?.windows(8).any(|w| w == b"/Encrypt") {
            // The encryption dictionary may stand in the trailer itself: nothing is damaged.
            match Self::load_full(&bytes.whole()?[start..], password) {
                Ok(d) => found = scanned(d),
                Err(e) if e == crypt::WRONG || e == LOCKED => return Err(e),
                Err(_) => {}
            }
        }
        if found.is_none() {
            // A damaged cross-reference table: rebuilt from the objects found (round 14).
            let fixed = repair::rebuild(&bytes.whole()?[start..]);
            if let Some(fixed) = fixed {
                let fixed = Bytes::from(fixed);
                found = match store::Document::open_lazy(&fixed, 0, password) {
                    // The packed objects of an encrypted file were not in reach.
                    store::Opened::Ready(d) if d.is_encrypted() => {
                        Self::load_full(fixed.whole()?, password).ok()
                    }
                    store::Opened::Ready(d) => Some(*d),
                    store::Opened::Locked if password.is_empty() => return Err(LOCKED.into()),
                    store::Opened::Locked => return Err(crypt::WRONG.into()),
                    store::Opened::Whole => Self::load_full(fixed.whole()?, password).ok(),
                }
                .and_then(scanned);
                if found.is_some() {
                    bytes = fixed;
                    repaired = true;
                }
            }
        }
        let (doc, (pages, labelled)) = if let Some(found) = found {
            found
        } else if let Some(was) = Self::read_earlier(&bytes, start, password, 1, earlier)? {
            return Ok(was);
        } else {
            let d = Self::load_full(&bytes.whole()?[start..], password)?;
            let scan = scan_pages(&d);
            (d, scan)
        };
        Ok(Read {
            doc,
            bytes,
            pages,
            labelled,
            repaired,
            earlier: false,
        })
    }

    /// The state before the damaged last save, when there is one: read if `wanted`, else the
    /// error that tells of it.
    fn read_earlier(
        bytes: &Bytes,
        start: usize,
        password: &str,
        pages: usize,
        wanted: bool,
    ) -> Result<Option<Read>, String> {
        let was = sound36::earlier(bytes, start, password, pages);
        let Some((bytes, (doc, (pages, labelled)))) = was.and_then(|(b, d)| Some((b, scanned(d)?)))
        else {
            return Ok(None);
        };
        if !wanted {
            return Err(EARLIER.into());
        }
        Ok(Some(Read {
            doc,
            bytes,
            pages,
            labelled,
            repaired: false,
            earlier: true,
        }))
    }

    /// The whole file through lopdf, decrypted with `password` when it is encrypted.
    fn load_full(bytes: &[u8], password: &str) -> Result<Document, String> {
        // Encrypted files through our own loader (AES-256, revision 6; user passwords).
        let encrypted = bytes.windows(8).any(|w| w == b"/Encrypt");
        let plain = store::load_whole(bytes);
        if plain.as_ref().is_ok_and(|d| {
            d.encryption_state.is_some() || !d.is_encrypted() && !d.objects.is_empty()
        }) || !encrypted
        {
            return plain.map(Into::into);
        }
        match crypt::load(bytes, password) {
            Ok(d) => Ok(d.into()),
            Err(e) if e == crypt::WRONG && password.is_empty() => Err(LOCKED.into()),
            Err(e) => Err(e),
        }
    }

    /// Whether every object of the file has been read: objects load on demand until an edit,
    /// a save or a whole-document query needs all of them (for benchmarks and tests).
    pub fn fully_loaded(&self) -> bool {
        self.doc.is_materialized()
    }

    /// Objects (number, generation) that are in the file and could not be read. Saving that
    /// writes the whole file again ([`Self::save_full`]) leaves them out, so a host can warn
    /// first; an update appended to the file keeps them. Loads every object.
    pub fn unreadable_objects(&self) -> &[(u32, u16)] {
        self.doc.unread()
    }

    /// Whether the document defines page labels (`/PageLabels`).
    pub fn has_page_labels(&self) -> bool {
        self.labelled
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Size and label of page `index`.
    pub fn page_info(&self, index: usize) -> Option<&PageInfo> {
        self.pages.get(index)
    }

    /// Fonts of the document (substitutes and embedded faces), for drawing glyph runs.
    pub fn fonts(&self) -> &FontManager {
        &self.fonts
    }

    /// Document title from the information dictionary.
    pub fn title(&self) -> Option<String> {
        let info = self.doc.trailer_ref().get(b"Info").ok()?;
        let d = resolve(&self.doc, info).as_dict().ok()?;
        let t = resolve(&self.doc, d.get(b"Title").ok()?).as_str().ok()?;
        let s = text_string(t).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }

    /// An entry of the document information dictionary (§14.3.3: `Author`, `Producer`…).
    pub fn info(&self, key: &str) -> Option<String> {
        let info = self.doc.trailer_ref().get(b"Info").ok()?;
        let d = resolve(&self.doc, info).as_dict().ok()?;
        let t = resolve(&self.doc, d.get(key.as_bytes()).ok()?)
            .as_str()
            .ok()?;
        let s = text_string(t).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }

    /// The PDF version in the file header (`1.7`, `2.0`).
    pub fn version(&self) -> String {
        self.doc.pdf_version().to_owned()
    }

    /// The bytes the document was opened from, with any saved updates appended. A large file
    /// read in pieces is read into memory for this; when that fails there are none, and
    /// [`Self::fault`] says why.
    pub fn bytes(&self) -> &[u8] {
        self.bytes.whole().unwrap_or_default()
    }

    /// Size of [`Self::bytes`], without reading them.
    pub fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    /// Tells one state of the saved file from another, without reading it.
    pub fn bytes_key(&self) -> (usize, usize) {
        self.bytes.key()
    }

    /// Why the file cannot be read any more: a drive that went away, or a file changed by
    /// another program. Nothing is drawn or saved from then on.
    pub fn fault(&self) -> Option<&str> {
        self.bytes.fault()
    }

    /// Whether the saved file has a signature.
    pub fn has_signature(&self) -> bool {
        if let Some(b) = self.bytes.memory() {
            // Asked for after every edit: a large file is searched once.
            let key = self.bytes.key();
            if let Some((of, found)) = self.signed39.get() {
                if of == key {
                    return found;
                }
            }
            let found = b.windows(10).any(|w| w == b"/ByteRange");
            self.signed39.set(Some((key, found)));
            return found;
        }
        self.signed_fields()
    }

    /// Render page `index` into a display list.
    pub fn render(&mut self, index: usize, opts: RenderOptions) -> Result<Page, String> {
        self.render_extra(index, opts, RenderExtra::default())
    }

    /// [`Self::render`] with BlueReader's extra choices (Night Mode text, overprint).
    pub fn render_extra(
        &mut self,
        index: usize,
        opts: RenderOptions,
        extra: RenderExtra,
    ) -> Result<Page, String> {
        let info = self.pages.get(index).ok_or("no such page")?.clone();
        let base = page_matrix(info.crop, info.rotate);
        // Printing follows the layers' print states (BlueReader round 8, navdata.rs).
        let print_hidden = extra.printing.then(|| self.print_hidden());
        let doc = &self.doc;
        let page = doc.get_dictionary(info.id).map_err(|e| e.to_string())?;
        let resources = inherited(doc, page, b"Resources").and_then(|o| o.as_dict().ok());
        let content = page_content(doc, page);
        // BlueEditor typing: the kept drawing of the page without the paragraph, when the
        // content is still that prefix plus the paragraph (`typing_fast`).
        let mut noting = typing31::Noting::default();
        let split = if typing31::plain_content(&extra) {
            self.typing.split(index, &content)
        } else {
            None
        };
        self.images.scale = extra.picture_scale;
        let mut shared = Shared {
            doc,
            fonts: &mut self.fonts,
            font_cache: &mut self.font_cache,
            images: &mut self.images,
            hidden: print_hidden.as_ref().unwrap_or(&self.hidden),
            opts,
        };
        let mut kept = None;
        if let Some(n) = split {
            if !self.typing.fresh(opts, base, self.hidden.len()) {
                let mut pi = Interp::new(
                    &mut shared,
                    base,
                    resources,
                    (info.width, info.height),
                    format!("p{index}"),
                );
                pi.run(&content[..n]);
                let rest = pi.at_rest(base);
                pi.finish();
                self.typing.chunks.clear();
                self.typing.drawn =
                    rest.then(|| (opts, base, self.hidden.len(), std::mem::take(&mut pi.out)));
            }
            kept = self.typing.drawing();
        }
        let mut it = Interp::new(
            &mut shared,
            base,
            resources,
            (info.width, info.height),
            if kept.is_some() {
                format!("p{index}t")
            } else {
                format!("p{index}")
            },
        );
        it.text_color = extra.text_color;
        it.no_text = extra.no_text;
        it.overprint = extra.overprint;
        if extra.print_what.content() {
            match (kept, split) {
                (Some(out), Some(n)) => {
                    it.out = out;
                    let rest = &content[n..];
                    match self.typing.tail_chunks(rest).map(<[_]>::to_vec) {
                        // The paragraph's line chunks: kept drawings for the lines whose
                        // bytes did not change, the others interpreted (round 12).
                        Some(ranges) => {
                            let first = ranges.first().map_or(rest.len(), |r| r.start);
                            let ranges_end = ranges.last().map_or(first, |r| r.end);
                            it.run(&rest[..first]);
                            noting.start((it.out.commands.len(), it.out.chars.len()));
                            let mut used = HashMap::new();
                            for r in ranges {
                                let bytes = &rest[r];
                                if let Some(d) = self.typing.chunks.remove(bytes) {
                                    it.out.commands.extend_from_slice(&d.commands);
                                    it.out.chars.extend_from_slice(&d.chars);
                                    noting.chunk(bytes, d.commands.len(), d.chars.len(), true);
                                    used.insert(bytes.to_vec(), d);
                                    continue;
                                }
                                let marks = (
                                    it.out.commands.len(),
                                    it.out.chars.len(),
                                    it.out.images.len(),
                                );
                                it.run(bytes);
                                let alone = it.at_rest(base) && it.out.images.len() == marks.2;
                                let (n, c) = (it.out.commands.len(), it.out.chars.len());
                                noting.chunk(bytes, n - marks.0, c - marks.1, alone);
                                if alone {
                                    used.insert(
                                        bytes.to_vec(),
                                        typing_fast::ChunkDrawing {
                                            commands: it.out.commands[marks.0..].to_vec(),
                                            chars: it.out.chars[marks.1..].to_vec(),
                                        },
                                    );
                                }
                            }
                            self.typing.chunks = used;
                            let end = ranges_end;
                            it.run(&rest[end..]);
                        }
                        None => it.run(rest),
                    }
                }
                _ => it.run(&content),
            }
        }
        it.finish();
        let mut links = Vec::new();
        if let Some(annots) = page
            .get(b"Annots")
            .ok()
            .and_then(|o| resolve(doc, o).as_array().ok())
        {
            let plain = |a: &Object| {
                extra.plain_widget.is_some() && a.as_reference().ok() == extra.plain_widget
            };
            let highlight = extra
                .field_tint
                .filter(|_| opts.annotations && !extra.printing);
            if let Some(c) = highlight {
                let fields: Vec<_> = annots
                    .iter()
                    .filter(|a| !plain(a))
                    .filter_map(|a| resolve(doc, a).as_dict().ok())
                    .filter(|_| extra.print_what.annotation(b"Widget"))
                    .filter_map(|d| {
                        let rect = no_zoom_rect(d, annot_rect(doc, d)?, extra.no_zoom);
                        Some((
                            rect,
                            widget_tint16::tint_of(doc, d, c, extra.required_tint)?,
                        ))
                    })
                    .collect();
                widget_tint16::under(&mut it, &fields);
            }
            let places = places39::Places::new(&self.pages);
            for a in annots {
                let Ok(d) = resolve(doc, a).as_dict() else {
                    continue;
                };
                let subtype = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
                let Some(rect) = annot_rect(doc, d) else {
                    continue;
                };
                if subtype == b"Link" {
                    if let Some(target) = link_target(doc, d, &places) {
                        links.push(Link {
                            rect: device_rect(base, rect),
                            target,
                        });
                    }
                }
                // §12.5.3: printing draws only annotations with the Print flag (bit 3).
                let print_flag = d
                    .get(b"F")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .is_some_and(|f| f & 4 != 0);
                if opts.annotations
                    && extra.print_what.annotation(subtype)
                    && (!extra.printing || print_flag)
                {
                    let rect = no_zoom_rect(d, rect, extra.no_zoom);
                    let start = it.out.commands.len();
                    draw_annotation(&mut it, doc, d, rect);
                    if let Some(c) = highlight
                        .filter(|_| !plain(a))
                        .and_then(|c| widget_tint16::tint_of(doc, d, c, extra.required_tint))
                    {
                        widget_tint16::over(&mut it.out.commands[start..], c);
                    }
                    // A viewer passes its zoom or a tint; thumbnails and exports pass neither.
                    let on_screen = extra.field_tint.is_some() || extra.no_zoom > 0.0;
                    if on_screen && !extra.printing && subtype == b"Widget" {
                        widget_tint16::combo_button(
                            &mut it,
                            doc,
                            d,
                            rect,
                            extra.field_tint.is_some(),
                        );
                    }
                }
            }
        }
        it.finish();
        let out = std::mem::take(&mut it.out);
        if let Some(n) = split {
            let rest = &content[n..];
            let end = self.typing.tail_chunks(rest).and_then(|r| r.last());
            let after = end.map_or(rest, |r| &rest[r.end..]).to_vec();
            let total = (out.commands.len(), out.chars.len());
            let hidden = self.hidden.len();
            self.typing
                .keep_last(noting, index, (opts, extra), base, hidden, &after, total);
        }
        // Never a page with holes in place of what could not be read.
        if let Some(e) = self.bytes.fault() {
            return Err(e.to_owned());
        }
        Ok(Page {
            list: PageList {
                width: info.width,
                height: info.height,
                commands: out.commands,
            },
            images: out.images,
            sharp_to: out.sharp_to,
            cut: out.cut,
            chars: out.chars,
            links,
            tags: out.tags,
            artifacts: out.artifacts,
        })
    }

    /// Bookmarks.
    pub fn outline(&self) -> Vec<OutlineItem> {
        let doc = &self.doc;
        let Some(root) = doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"Outlines").ok())
            .and_then(|o| resolve(doc, o).as_dict().ok())
        else {
            return Vec::new();
        };
        let mut seen = HashSet::new();
        outline_children(
            doc,
            root,
            &places39::Places::many(&self.pages),
            &mut seen,
            0,
        )
    }

    /// Page index of a page object.
    fn page_index(pages: &[PageInfo], id: ObjectId) -> Option<usize> {
        pages.iter().position(|p| p.id == id)
    }
}

/// Sizes, rotations and labels of every page in page tree order, and whether the document
/// has `/PageLabels` (§7.7.3, §12.4.2).
pub(crate) fn scan_pages(doc: &Document) -> (Vec<PageInfo>, bool) {
    let ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let labels = page_labels(doc, ids.len());
    let labelled = doc.catalog().is_ok_and(|c| c.has(b"PageLabels"));
    let pages = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let d = doc.get_dictionary(id).ok();
            let media = d
                .and_then(|d| rect_of(doc, inherited(doc, d, b"MediaBox")))
                .unwrap_or([0.0, 0.0, 612.0, 792.0]);
            let crop = d
                .and_then(|d| rect_of(doc, inherited(doc, d, b"CropBox")))
                .map_or(media, |c| {
                    // The crop box is clipped to the media box.
                    let r = [
                        c[0].max(media[0]),
                        c[1].max(media[1]),
                        c[2].min(media[2]),
                        c[3].min(media[3]),
                    ];
                    if r[2] - r[0] >= 1.0 && r[3] - r[1] >= 1.0 {
                        r
                    } else {
                        media
                    }
                });
            let rotate = d
                .and_then(|d| inherited(doc, d, b"Rotate"))
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0)
                .rem_euclid(360);
            let rotate = (rotate / 90 * 90) as u16;
            let (w, h) = (crop[2] - crop[0], crop[3] - crop[1]);
            let (width, height) = if rotate % 180 == 90 { (h, w) } else { (w, h) };
            PageInfo {
                width: width.min(14_400.0),
                height: height.min(14_400.0),
                rotate,
                label: labels
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| (i + 1).to_string()),
                id,
                crop,
            }
        })
        .collect();
    (pages, labelled)
}

/// Bytes of a page's content after which no further stream is added (one stream may be larger):
/// `Contents` can name the same stream thousands of times.
const MAX_JOINED: usize = filters::MAX_DECODED / 2;

fn page_content(doc: &Document, page: &Dictionary) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(c) = page.get(b"Contents") else {
        return out;
    };
    let streams: Vec<&Object> = match resolve(doc, c) {
        Object::Array(a) => a.iter().collect(),
        o => vec![o],
    };
    for s in streams {
        if out.len() >= MAX_JOINED {
            break;
        }
        if let Ok(st) = resolve(doc, s).as_stream() {
            if let Ok(b) = filters::stream_bytes(doc, st) {
                // The first stream, mostly the only one, is not copied.
                if out.is_empty() {
                    out = b;
                } else {
                    out.extend_from_slice(&b);
                }
                out.push(b'\n');
            }
        }
    }
    out
}

fn annot_rect(doc: &Document, d: &Dictionary) -> Option<[f32; 4]> {
    let o = d.get(b"Rect").ok().map(|o| resolve(doc, o))?;
    let a = o.as_array().ok()?;
    let v: Vec<f32> = a
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    let [x0, y0, x1, y1] = <[f32; 4]>::try_from(v.as_slice()).ok()?;
    Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
}

/// A user-space rectangle on the page in page points (left, top, right, bottom).
fn device_rect(base: M, r: [f32; 4]) -> [f32; 4] {
    let pts = [
        interp::apply(base, r[0], r[1]),
        interp::apply(base, r[2], r[3]),
        interp::apply(base, r[0], r[3]),
        interp::apply(base, r[2], r[1]),
    ];
    let xs = pts.iter().map(|p| p.0);
    let ys = pts.iter().map(|p| p.1);
    [
        xs.clone().fold(f32::INFINITY, f32::min),
        ys.clone().fold(f32::INFINITY, f32::min),
        xs.fold(f32::NEG_INFINITY, f32::max),
        ys.fold(f32::NEG_INFINITY, f32::max),
    ]
}

/// Draw an annotation's normal appearance (§12.5.5) or a stand-in for markup without one.
/// The rectangle a NoZoom annotation is drawn in: `rect` (user space) scaled by `k` about its
/// upper left corner (§12.5.3: it stays the same size on screen whatever the zoom).
fn no_zoom_rect(d: &Dictionary, rect: [f32; 4], k: f32) -> [f32; 4] {
    let flags = d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
    if flags & 8 == 0 || !(k > 0.0 && k.is_finite()) {
        return rect;
    }
    let (x0, y0, x1, y1) = (
        rect[0].min(rect[2]),
        rect[1].min(rect[3]),
        rect[0].max(rect[2]),
        rect[1].max(rect[3]),
    );
    [x0, y1 - (y1 - y0) * k, x0 + (x1 - x0) * k, y1]
}

fn draw_annotation<'a>(
    it: &mut Interp<'_, 'a>,
    doc: &'a Document,
    d: &'a Dictionary,
    rect: [f32; 4],
) {
    let flags = d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
    let subtype = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
    if flags & (2 | 32) != 0 || subtype == b"Popup" {
        return;
    }
    // Replies (§12.5.6.2 /IRT) show in the comment list, not on the page.
    if d.has(b"IRT") && d.get(b"RT").and_then(Object::as_name).ok() != Some(b"Group") {
        return;
    }
    let ap = d
        .get(b"AP")
        .ok()
        .map(|o| resolve(doc, o))
        .and_then(|o| o.as_dict().ok())
        .and_then(|ap| ap.get(b"N").ok())
        .map(|n| resolve(doc, n));
    let stream = match ap {
        Some(Object::Stream(s)) => Some(s),
        Some(Object::Dictionary(states)) => {
            let state = d.get(b"AS").and_then(Object::as_name).ok();
            state
                .and_then(|s| states.get(s).ok())
                .map(|o| resolve(doc, o))
                .and_then(|o| o.as_stream().ok())
        }
        _ => None,
    };
    // Form fields without an appearance, or in a form that asks for new ones, are drawn from
    // their dictionaries (§12.7.4.3, §12.7.3 /NeedAppearances).
    if subtype == b"Widget" && widget_look15::draw(it, doc, d, rect, ap.is_some()) {
        return;
    }
    if let Some(s) = stream {
        let Ok(content) = filters::stream_bytes(doc, s) else {
            return;
        };
        let nums = |k: &[u8]| -> Vec<f32> {
            s.dict
                .get(k)
                .ok()
                .map(|o| resolve(doc, o))
                .and_then(|o| o.as_array().ok())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| resolve(doc, o).as_float().ok())
                        .collect()
                })
                .unwrap_or_default()
        };
        let matrix = <[f32; 6]>::try_from(nums(b"Matrix").as_slice()).unwrap_or(interp::IDENTITY);
        let Ok(bbox) = <[f32; 4]>::try_from(nums(b"BBox").as_slice()) else {
            return;
        };
        // Transformed bounding box, then the map from it onto Rect (Algorithm 8.1).
        let corners = [
            interp::apply(matrix, bbox[0], bbox[1]),
            interp::apply(matrix, bbox[2], bbox[3]),
            interp::apply(matrix, bbox[0], bbox[3]),
            interp::apply(matrix, bbox[2], bbox[1]),
        ];
        let xs = corners.iter().map(|c| c.0);
        let ys = corners.iter().map(|c| c.1);
        let (x0, x1) = (
            xs.clone().fold(f32::INFINITY, f32::min),
            xs.fold(f32::NEG_INFINITY, f32::max),
        );
        let (y0, y1) = (
            ys.clone().fold(f32::INFINITY, f32::min),
            ys.fold(f32::NEG_INFINITY, f32::max),
        );
        if !(x1 - x0 > 1e-3 && y1 - y0 > 1e-3) {
            return;
        }
        let sx = (rect[2] - rect[0]) / (x1 - x0);
        let sy = (rect[3] - rect[1]) / (y1 - y0);
        let a = [sx, 0.0, 0.0, sy, rect[0] - x0 * sx, rect[1] - y0 * sy];
        let res = s
            .dict
            .get(b"Resources")
            .ok()
            .map(|o| resolve(doc, o))
            .and_then(|o| o.as_dict().ok());
        it.run_form(&content, mul(matrix, a), Some(&bbox), res);
    } else if let Some((content, alpha)) = annot::fallback_appearance(doc, d, rect) {
        it.set_fill_alpha(alpha);
        it.run_form(&content, interp::IDENTITY, None, None);
        it.set_fill_alpha(1.0);
    }
}

fn dest_target<'a>(
    doc: &'a Document,
    dest: &'a Object,
    to: &places39::Places<'a>,
    depth: u32,
) -> Option<LinkTarget> {
    if depth > 8 {
        return None;
    }
    match resolve(doc, dest) {
        Object::Array(a) => {
            let index = match a.first()? {
                Object::Reference(id) => to.index(*id)?,
                Object::Integer(i) => usize::try_from(*i).ok()?,
                _ => return None,
            };
            let info = to.pages.get(index)?;
            let kind = a.get(1).and_then(|o| o.as_name().ok()).unwrap_or(b"Fit");
            let top_user = match kind {
                b"XYZ" => a.get(3).and_then(|o| resolve(doc, o).as_float().ok()),
                b"FitH" | b"FitBH" => a.get(2).and_then(|o| resolve(doc, o).as_float().ok()),
                b"FitR" => a.get(5).and_then(|o| resolve(doc, o).as_float().ok()),
                _ => None,
            };
            let top = top_user.map(|y| {
                let base = page_matrix(info.crop, info.rotate);
                interp::apply(base, info.crop[0], y)
                    .1
                    .clamp(0.0, info.height)
            });
            Some(LinkTarget::Page { index, top })
        }
        Object::Dictionary(d) => dest_target(doc, d.get(b"D").ok()?, to, depth + 1),
        Object::String(name, _) | Object::Name(name) => {
            dest_target(doc, to.named(doc, name)?, to, depth + 1)
        }
        _ => None,
    }
}

/// Look up a named destination (`/Dests` dictionary or the `/Names /Dests` name tree).
fn named_dest<'a>(doc: &'a Document, name: &[u8]) -> Option<&'a Object> {
    let cat = doc.catalog().ok()?;
    if let Some(d) = cat
        .get(b"Dests")
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())
    {
        if let Ok(v) = d.get(name) {
            return Some(resolve(doc, v));
        }
    }
    let names = cat
        .get(b"Names")
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())?;
    let tree = names
        .get(b"Dests")
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())?;
    // Branches whose limits leave the name out are not read.
    let mut seen = HashSet::new();
    let mut stack = vec![tree];
    while let Some(node) = stack.pop() {
        if let Some(n) = node
            .get(b"Names")
            .ok()
            .and_then(|o| resolve(doc, o).as_array().ok())
        {
            for pair in n.chunks(2) {
                if let [k, v] = pair {
                    if resolve(doc, k).as_str().ok() == Some(name) {
                        return Some(resolve(doc, v));
                    }
                }
            }
        }
        let Some(kids) = node
            .get(b"Kids")
            .ok()
            .and_then(|o| resolve(doc, o).as_array().ok())
        else {
            continue;
        };
        for k in kids.iter().rev() {
            if k.as_reference().is_ok_and(|id| !seen.insert(id)) {
                continue;
            }
            let Ok(kd) = resolve(doc, k).as_dict() else {
                continue;
            };
            if let Some(lim) = kd
                .get(b"Limits")
                .ok()
                .and_then(|o| resolve(doc, o).as_array().ok())
            {
                let lo = lim.first().and_then(|o| resolve(doc, o).as_str().ok());
                let hi = lim.get(1).and_then(|o| resolve(doc, o).as_str().ok());
                if let (Some(lo), Some(hi)) = (lo, hi) {
                    if name < lo || name > hi {
                        continue;
                    }
                }
            }
            stack.push(kd);
        }
    }
    None
}

fn action_target<'a>(
    doc: &'a Document,
    a: &'a Dictionary,
    to: &places39::Places<'a>,
) -> Option<LinkTarget> {
    match a.get(b"S").and_then(Object::as_name).ok()? {
        b"GoTo" => dest_target(doc, a.get(b"D").ok()?, to, 0),
        b"URI" => {
            let u = resolve(doc, a.get(b"URI").ok()?).as_str().ok()?;
            Some(LinkTarget::Uri(String::from_utf8_lossy(u).into_owned()))
        }
        _ => None,
    }
}

fn link_target<'a>(
    doc: &'a Document,
    d: &'a Dictionary,
    to: &places39::Places<'a>,
) -> Option<LinkTarget> {
    if let Ok(dest) = d.get(b"Dest") {
        return dest_target(doc, dest, to, 0);
    }
    let a = resolve(doc, d.get(b"A").ok()?).as_dict().ok()?;
    action_target(doc, a, to)
}

fn outline_children<'a>(
    doc: &'a Document,
    parent: &Dictionary,
    to: &places39::Places<'a>,
    seen: &mut HashSet<ObjectId>,
    depth: u32,
) -> Vec<OutlineItem> {
    let mut out = Vec::new();
    if depth > 32 {
        return out;
    }
    let mut next = parent
        .get(b"First")
        .ok()
        .and_then(|o| o.as_reference().ok());
    while let Some(id) = next {
        if !seen.insert(id) || seen.len() > 100_000 {
            break;
        }
        let Ok(d) = doc.get_dictionary(id) else { break };
        let mut item = outline27::entry(doc, Some(id), d, to);
        item.children = outline_children(doc, d, to, seen, depth + 1);
        out.push(item);
        next = d.get(b"Next").ok().and_then(|o| o.as_reference().ok());
    }
    out
}

/// Optional content groups that are off in the default configuration (§8.11.4.3).
fn hidden_groups(doc: &Document) -> HashSet<ObjectId> {
    let mut out = HashSet::new();
    let Some(props) = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"OCProperties").ok())
        .and_then(|o| resolve(doc, o).as_dict().ok())
    else {
        return out;
    };
    let refs = |o: Option<&Object>| -> Vec<ObjectId> {
        o.map(|o| resolve(doc, o))
            .and_then(|o| o.as_array().ok())
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default()
    };
    let Some(d) = props
        .get(b"D")
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())
    else {
        return out;
    };
    if d.get(b"BaseState").and_then(Object::as_name).ok() == Some(b"OFF") {
        let on: HashSet<ObjectId> = refs(d.get(b"ON").ok()).into_iter().collect();
        for g in refs(props.get(b"OCGs").ok()) {
            if !on.contains(&g) {
                out.insert(g);
            }
        }
    }
    out.extend(refs(d.get(b"OFF").ok()));
    out
}

#[cfg(test)]
mod arrange_tests;
#[cfg(test)]
mod color_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod forms_tests;
#[cfg(test)]
mod objects_tests;
#[cfg(test)]
mod outside31_tests;
#[cfg(test)]
mod paragraph_push_tests;
#[cfg(test)]
mod paragraph_tests;
#[cfg(test)]
mod render13_tests;
#[cfg(test)]
mod round38_tests;
#[cfg(test)]
mod templates_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_ops_tests;
