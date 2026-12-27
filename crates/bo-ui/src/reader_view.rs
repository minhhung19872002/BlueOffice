//! BlueReader document area: pages of a PDF laid out in one of four page layouts, zoomed and
//! rotated, drawn from GPU page images kept by the host ([`PdfStore`]); text selection, search
//! hits and links come from each page's text layer.
use bo_pdfread::{Link, LinkTarget, PdfDocument, RenderOptions, TextLayer};
use bo_render::{Command, PageList, Rgba};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Page images kept by a backend.
pub trait PdfStore {
    /// Draw `list` at `scale` device pixels per point into image `key`; `images` resolves the
    /// list's picture ids and `fonts` its faces.
    fn update(
        &mut self,
        key: usize,
        list: &PageList,
        fonts: &bo_text::FontManager,
        images: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
    ) -> Result<(), String>;
    /// Draw only `band` (left, top, width, height in device pixels) of image `key`, which was
    /// drawn before at `scale` (BlueEditor's typing); stores without bands draw it all.
    fn update_band(
        &mut self,
        key: usize,
        list: &PageList,
        fonts: &bo_text::FontManager,
        images: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
        band: [u32; 4],
    ) -> Result<(), String> {
        let _ = band;
        self.update(key, list, fonts, images, scale)
    }
    /// Forget image `key`.
    fn remove(&mut self, key: usize);
}

/// Page cache budget (display lists, text, decoded images), bytes. 12 MB since round 8: after
/// 80 wheel notches and 40 × PgDn through the 1 202-page manual 14 MB less private memory than
/// 32 MB, same latency.
const CACHE_BYTES: usize = 12 * 1024 * 1024;

/// Memory settings for measuring (round 8): `BO_READER_CACHE_MB` (page cache budget) and
/// `BO_READER_NEIGHBOURS` (0: none, 1: the next page only, 2: one each way; default 3: the
/// page ahead in the direction of the last scroll).
fn mem_setting(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn cache_budget() -> usize {
    static V: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *V.get_or_init(|| mem_setting("BO_READER_CACHE_MB", CACHE_BYTES >> 20) << 20)
}

fn neighbours() -> usize {
    static V: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *V.get_or_init(|| mem_setting("BO_READER_NEIGHBOURS", 3))
}

/// Key of page `i`'s thumbnail image in the store.
pub const THUMB_KEY: usize = 1 << 24;
/// Key of the one preview image (print preview) in the store.
pub const PREVIEW_KEY: usize = 2 << 24;

/// How pages are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// One page at a time.
    Single,
    /// All pages in a column.
    Continuous,
    /// Two pages side by side, one spread at a time.
    Facing,
    /// Spreads in a column.
    ContinuousFacing,
}

/// How the zoom follows the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// A fixed zoom.
    None,
    /// The whole page fits.
    Page,
    /// The page width fits.
    Width,
}

/// Zoom steps of the zoom-in / zoom-out commands and Ctrl + wheel (fractions of 100 %): the
/// reference reader's preset list (measured, round 5; 300 % and 1200 % measured in round 15).
/// The current page's fit page / fit width / fit visible zooms are steps too
/// ([`ReaderView::step_zoom`]).
pub const ZOOM_STEPS: [f32; 20] = [
    0.01, 0.0833, 0.125, 0.25, 0.3333, 0.5, 0.6667, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0,
    12.0, 16.0, 32.0, 64.0,
];
const MIN_ZOOM: f32 = 0.01;
const MAX_ZOOM: f32 = 64.0;

/// A rendered page kept for drawing, selection and search.
pub(crate) struct Rendered {
    pub(crate) list: PageList,
    images: HashMap<String, Arc<bo_pdfread::Image>>,
    /// Largest scale `images` are good for ([`bo_pdfread::Page::sharp_to`]).
    sharp_to: Option<f32>,
    pub(crate) text: crate::reader_typed31::PageText,
    /// The drawing's name when typing can change it in place (`reader_typed31`).
    pub(crate) typed: Option<u64>,
    links: Vec<Link>,
    /// Glyphs drawn as outlines (the text engine refused a font).
    pub(crate) paths: bool,
}

/// A text selection: page and first / last character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// Page index.
    pub page: usize,
    /// First character (content order).
    pub a: usize,
    /// Last character.
    pub b: usize,
}

/// One search hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    /// Page index.
    pub page: usize,
    /// First character.
    pub a: usize,
    /// Last character.
    pub b: usize,
}

/// A search reading the document page by page: from the current page to the end, then from
/// the first page, so the first hit after the current page shows before the rest is read.
#[derive(Debug, Clone)]
struct SearchJob {
    query: String,
    match_case: bool,
    whole_word: bool,
    ignore_marks: bool,
    start: usize,
    /// Pages passed so far (in search order).
    done: usize,
    /// Pages an index kept in the document rules out, with the mark they had (round 30).
    without: Vec<Option<u64>>,
}

/// The document view.
pub struct ReaderView {
    doc: PdfDocument,
    /// Page sizes in points after the document's and the view's rotation.
    sizes: Vec<(f32, f32)>,
    rotation: u16,
    zoom: f32,
    fit: Fit,
    layout: Layout,
    /// View rectangle in window pixels.
    frame: [f32; 4],
    /// The window has a scroll bar for pages wider than the view.
    bar: bool,
    /// Pages the last search read (the index of the document rules out the others).
    last_read30: usize,
    /// Searches leave accents aside.
    ignore_marks: bool,
    /// Device pixels per logical pixel.
    dpi: f32,
    scroll: (f32, f32),
    /// Page rectangles in content pixels (x, y, w, h) and the content size.
    rects: Vec<[f32; 4]>,
    content: (f32, f32),
    cache: HashMap<usize, Rendered>,
    lru: VecDeque<usize>,
    /// The pages as they were laid out last.
    infos: Vec<Option<bo_pdfread::PageInfo>>,
    /// Pages drawn after a change nobody asked about yet (`edited37`).
    drawn_since38: HashSet<usize>,
    /// Images in the store: key → (scale, generation).
    drawn: HashMap<usize, (f32, u64)>,
    /// Page content changed (annotation added): images older than this are stale.
    generation: Vec<u64>,
    /// Pages whose content changed only inside a box (page points): drawn again by band.
    bands: HashMap<usize, [f32; 4]>,
    /// The page typed in as it was before the last key.
    last_typed: Option<(usize, Rendered)>,
    selection: Option<Selection>,
    hits: Vec<Hit>,
    current_hit: Option<usize>,
    /// A search still reading pages (continued by [`ReaderView::search_step`]).
    search: Option<SearchJob>,
    /// Pages shown by thumbnails (index, scale) wanted this frame.
    thumbs_wanted: Vec<(usize, f32)>,
    /// Layout pass needed.
    stale: bool,
    /// Gap between pages and the margin around them (logical pixels).
    gap: f32,
    /// Spreads start with a single first page (cover) in facing layouts.
    cover: bool,
    /// Night Mode: pages drawn in the dark scheme (dark paper, grey text).
    night: bool,
    /// High contrast: colours of the sheet and the text.
    contrast: Option<(bo_render::Rgba, bo_render::Rgba)>,
    /// Tint of fields that have to be filled in, when it is another one.
    required_tint: Option<bo_render::Rgba>,
    /// BlueEditor's selected text drawn into a page image (`editor_selhi9`).
    pub(crate) text_mark9: Option<(usize, Vec<[f32; 4]>)>,
    /// A page just rendered that is not whole ([`bo_pdfread::Page::cut`]).
    pub(crate) cut38: Option<usize>,
    /// Scroll position of the last `prepare` and the direction scrolled (up: true), for the
    /// page drawn ahead.
    prepared_y: f32,
    scrolled_up: bool,
    /// Reverse View: spreads read right to left.
    reverse: bool,
    /// First page of the spread shown in single and facing layouts.
    single_page: usize,
    /// The page last gone to and the scroll position it got: it is the current one until the
    /// view scrolls (a short or last page does not reach the middle of the view).
    went: Option<(usize, f32)>,
    /// Pages too large to keep whole at this zoom: the part drawn (device pixels from the
    /// page's top-left corner: x, y, width, height).
    crops: HashMap<usize, [f32; 4]>,
    /// Preview image wanted this frame (page, scale) and the one drawn (page, scale, generation).
    preview_wanted: Option<(usize, f32)>,
    preview_drawn: Option<(usize, f32, u64)>,
    /// Print preview images wanted (page, scale) and drawn (page, scale, generation).
    previews_wanted: Vec<(usize, f32)>,
    previews_drawn: Vec<Option<(usize, f32, u64)>>,
    /// The preview images are drawn as printed: the parts chosen and overprinting (round 20);
    /// `None` for the loupe, which shows the page as on screen.
    preview_print: Option<(bo_pdfread::PrintWhat, bool)>,
    /// Other panes of a split window (frame, scroll): their pages are kept drawn too.
    extra_views: Vec<([f32; 4], (f32, f32))>,
    /// Form fields drawn on this background (Highlight Fields, BlueReader round 11).
    field_tint: Option<bo_render::Rgba>,
    /// The widget drawn without the tint, and its page (round 31).
    plain_widget: Option<(usize, (u32, u16))>,
    /// Comments left out and every line drawn hair-thin (BlueReader round 24).
    pub(crate) hide_comments: bool,
    pub(crate) thin_lines: bool,
}

/// Largest page image side and area (device pixels) drawn whole; larger pages at high zoom
/// draw only the part around the view.
const MAX_IMAGE_SIDE: f32 = 8192.0;
const MAX_IMAGE_AREA: f32 = 32.0 * 1024.0 * 1024.0;

/// Points to device pixels at 100 % zoom and a scale of 1 (96 / 72).
const PT: f32 = 96.0 / 72.0;

impl ReaderView {
    /// View `doc`.
    pub fn new(doc: PdfDocument) -> Self {
        let n = doc.page_count();
        let mut v = Self {
            doc,
            sizes: Vec::new(),
            rotation: 0,
            zoom: 1.0,
            fit: Fit::Width,
            layout: if n == 1 {
                Layout::Single
            } else {
                Layout::Continuous
            },
            frame: [0.0, 0.0, 800.0, 600.0],
            bar: false,
            last_read30: 0,
            ignore_marks: false,
            dpi: 1.0,
            scroll: (0.0, 0.0),
            rects: Vec::new(),
            content: (0.0, 0.0),
            cache: HashMap::new(),
            lru: VecDeque::new(),
            drawn: HashMap::new(),
            drawn_since38: HashSet::new(),
            generation: vec![0; n],
            infos: Vec::new(),
            bands: HashMap::new(),
            last_typed: None,
            selection: None,
            hits: Vec::new(),
            current_hit: None,
            search: None,
            thumbs_wanted: Vec::new(),
            stale: true,
            gap: 6.0,
            cover: true,
            night: false,
            contrast: None,
            required_tint: None,
            field_tint: None,
            plain_widget: None,
            hide_comments: false,
            thin_lines: false,
            text_mark9: None,
            cut38: None,
            prepared_y: 0.0,
            scrolled_up: false,
            reverse: false,
            single_page: 0,
            went: None,
            crops: HashMap::new(),
            preview_wanted: None,
            preview_drawn: None,
            previews_wanted: Vec::new(),
            previews_drawn: Vec::new(),
            preview_print: None,
            extra_views: Vec::new(),
        };
        v.update_sizes();
        v
    }

    /// The document.
    pub fn doc(&self) -> &PdfDocument {
        &self.doc
    }

    /// The document, for comments and saving.
    pub fn doc_mut(&mut self) -> &mut PdfDocument {
        &mut self.doc
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }

    fn update_sizes(&mut self) {
        let infos = 0..self.doc.page_count();
        self.infos = infos.map(|i| self.doc.page_info(i).cloned()).collect();
        self.sizes = (0..self.doc.page_count())
            .map(|i| {
                let info = self.doc.page_info(i);
                let (w, h) = info.map_or((612.0, 792.0), |p| (p.width, p.height));
                if self.rotation % 180 == 90 {
                    (h, w)
                } else {
                    (w, h)
                }
            })
            .collect();
        self.stale = true;
    }

    /// Page size in points as shown.
    pub fn page_size(&self, i: usize) -> (f32, f32) {
        self.sizes.get(i).copied().unwrap_or((612.0, 792.0))
    }

    /// Device pixels per point.
    pub fn px_per_pt(&self) -> f32 {
        self.zoom * PT * self.dpi
    }

    /// Zoom (1 = 100 %).
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Fit mode.
    pub fn fit(&self) -> Fit {
        self.fit
    }

    /// Page layout.
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// View rotation in degrees.
    pub fn rotation(&self) -> u16 {
        self.rotation
    }

    /// Set the view rectangle (window pixels) and the display scale.
    pub fn set_frame(&mut self, frame: [f32; 4], dpi: f32) {
        if self.frame != frame || (self.dpi - dpi).abs() > 1e-4 {
            let anchor = self.anchor();
            self.frame = frame;
            self.dpi = dpi;
            self.stale = true;
            self.relayout();
            self.restore_anchor(anchor);
        }
    }

    /// View rectangle.
    pub fn frame(&self) -> [f32; 4] {
        self.frame
    }

    /// Gap between pages and around them in logical pixels (6 normally; Full Screen uses 1).
    pub fn set_gap(&mut self, gap: f32) {
        if (self.gap - gap).abs() > f32::EPSILON {
            self.gap = gap.max(0.0);
            self.stale = true;
        }
    }

    fn margin(&self) -> f32 {
        (self.gap * self.dpi).round()
    }

    /// Pages in each row of the layout.
    fn rows(&self) -> Vec<Vec<usize>> {
        let n = self.sizes.len();
        match self.layout {
            Layout::Single | Layout::Continuous => (0..n).map(|i| vec![i]).collect(),
            Layout::Facing | Layout::ContinuousFacing => {
                let mut rows = Vec::new();
                let mut i = 0;
                if self.cover && n > 0 {
                    rows.push(vec![0]);
                    i = 1;
                }
                while i < n {
                    if i + 1 < n {
                        rows.push(if self.reverse {
                            vec![i + 1, i]
                        } else {
                            vec![i, i + 1]
                        });
                    } else {
                        rows.push(vec![i]);
                    }
                    i += 2;
                }
                rows
            }
        }
    }

    /// The row holding page `i`.
    fn row_of(&self, i: usize) -> Vec<usize> {
        self.rows()
            .into_iter()
            .find(|r| r.contains(&i))
            .unwrap_or_else(|| vec![i])
    }

    /// The zoom fit `fit` would give in the current frame (`None` for [`Fit::None`]).
    fn fit_value(&self, fit: Fit) -> Option<f32> {
        if fit == Fit::None || self.sizes.is_empty() {
            return None;
        }
        let m = self.margin();
        let [_, _, fw, fh] = self.frame;
        let cur = self.current_page();
        let row = self.row_of(cur);
        let row_pt = |r: &[usize]| r.iter().map(|&i| self.page_size(i).0).sum::<f32>();
        // Fit width fits the widest row of the document (a landscape page among portrait
        // ones sets the zoom, like the reference reader); fit page fits the current row.
        let (w, gaps) = if fit == Fit::Width {
            self.rows()
                .iter()
                .map(|r| (row_pt(r), r.len().saturating_sub(1)))
                .fold((0.0_f32, 0), |a, b| if b.0 > a.0 { b } else { a })
        } else {
            (row_pt(&row), row.len().saturating_sub(1))
        };
        let h = row
            .iter()
            .map(|&i| self.page_size(i).1)
            .fold(0.0_f32, f32::max);
        let per_pt = PT * self.dpi;
        // 125 %: the widest page spans the view less 7.5 px on each side.
        let mm = self.gap * self.dpi;
        let zw = (fw - 2.0 * mm - gaps as f32 * m) / (w * per_pt);
        let zh = (fh - 2.0 * m - 2.0) / (h * per_pt);
        let z = if fit == Fit::Width { zw } else { zw.min(zh) };
        (z.is_finite() && z > 0.0).then(|| z.clamp(MIN_ZOOM, MAX_ZOOM))
    }

    fn fit_zoom(&mut self) {
        if let Some(z) = self.fit_value(self.fit) {
            // Round 14: a fitted zoom that changes (window resized, first layout) rebuilds the
            // lists like `set_zoom`: NoZoom notes and hairlines depend on the zoom (a note
            // sized at the first, smaller window's zoom was drawn 1.4 × too large).
            if (z - self.zoom).abs() > self.zoom * 1e-3 {
                self.cache_reset_lines();
            }
            self.zoom = z;
        }
    }

    /// Left and right edges and top (page points) of what page `i` paints (glyph ink, paths)
    /// when the page is read.
    fn ink_span(&self, i: usize) -> Option<(f32, f32, f32)> {
        let r = self.cache.get(&i)?;
        let b = crate::reader_ink15::content_box(&r.list, self.doc.fonts())?;
        Some((b[0], b[2], b[1]))
    }

    /// The zoom of the reference's Fit Visible (Ctrl+3): fit width × page width / ink width
    /// of the current page (`reader_ink15`; 437.8 pt of a 612 pt page gives 188.77 % where
    /// fit width gives 135.10 %); `None` until the page is read or when it paints nothing.
    fn visible_value(&self) -> Option<f32> {
        if !self.rotation.is_multiple_of(180) {
            return None;
        }
        let i = self.current_page();
        let (a, b, _) = self.ink_span(i)?;
        let (pw, _) = self.page_size(i);
        let zw = self.fit_value(Fit::Width)?;
        let z = zw * pw / (b - a).max(1.0);
        Some(z.clamp(MIN_ZOOM, MAX_ZOOM))
    }

    /// Fit Visible: zoom to the width of the current page's content and scroll its left edge
    /// to the view's margin (falls back to fit width for a page without text).
    pub fn fit_visible(&mut self) {
        let i = self.current_page();
        self.ensure(i);
        let (Some(z), Some((a, _, top))) = (self.visible_value(), self.ink_span(i)) else {
            self.set_fit(Fit::Width);
            return;
        };
        // The span first: a new zoom drops the page's lists (and its text).
        self.set_zoom(z);
        if let Some(r) = self.rects.get(i).copied() {
            let mm = self.gap * self.dpi;
            let s = self.px_per_pt();
            self.scroll.0 = r[0] + a * s - mm;
            // The reference also scrolls near the content's top (measured on the 12-page test
            // document: view top at 52.8 pt for ink from 65.2 pt).
            self.scroll.1 = r[1] + (top - 12.4).max(0.0) * s;
            self.clamp_scroll();
        }
    }

    /// Lay the pages out for the current zoom, layout and frame.
    fn relayout(&mut self) {
        if !self.stale {
            return;
        }
        self.stale = false;
        self.fit_zoom();
        let s = self.px_per_pt();
        let m = self.margin();
        let fw = self.frame[2];
        let rows = self.rows();
        let mut rects = vec![[0.0_f32; 4]; self.sizes.len()];
        let mut y = m;
        let mut max_w = 0.0_f32;
        let row_w = |r: &Vec<usize>| -> f32 {
            r.iter()
                .map(|&i| (self.page_size(i).0 * s).round())
                .sum::<f32>()
                + (r.len().saturating_sub(1)) as f32 * m
        };
        for r in &rows {
            max_w = max_w.max(row_w(r));
        }
        let content_w = (max_w + 2.0 * m).max(fw);
        for r in &rows {
            let w = row_w(r);
            let h = r
                .iter()
                .map(|&i| (self.page_size(i).1 * s).round())
                .fold(0.0_f32, f32::max);
            let mut x = ((content_w - w) / 2.0).round();
            for &i in r {
                let (pw, ph) = (
                    (self.page_size(i).0 * s).round(),
                    (self.page_size(i).1 * s).round(),
                );
                rects[i] = [x, y + ((h - ph) / 2.0).round(), pw, ph];
                x += pw + m;
            }
            y += h + m;
        }
        self.rects = rects;
        self.content = (content_w, y);
        self.clamp_scroll();
    }

    fn clamp_scroll(&mut self) {
        let [_, _, fw, fh] = self.frame;
        let (lo, hi) = self.scroll_range_y();
        self.scroll.1 = self.scroll.1.clamp(lo, hi.max(lo));
        self.scroll.0 = self.scroll.0.clamp(0.0, (self.content.0 - fw).max(0.0));
        let _ = fh;
    }

    /// Vertical scroll range: the whole document, or the current spread in single layouts.
    fn scroll_range_y(&self) -> (f32, f32) {
        let fh = self.frame[3];
        match self.layout {
            Layout::Continuous | Layout::ContinuousFacing => {
                (0.0, (self.content.1 - fh + self.under_bar()).max(0.0))
            }
            Layout::Single | Layout::Facing => {
                let cur = self.single_page;
                let row = self.row_of(cur);
                let top = row
                    .iter()
                    .filter_map(|&i| self.rects.get(i))
                    .map(|r| r[1])
                    .fold(f32::INFINITY, f32::min);
                let bottom = row
                    .iter()
                    .filter_map(|&i| self.rects.get(i))
                    .map(|r| r[1] + r[3])
                    .fold(0.0_f32, f32::max);
                if !top.is_finite() {
                    return (0.0, 0.0);
                }
                let m = self.margin();
                let lo = top - m;
                let hi = (bottom + m - fh + self.under_bar()).max(lo);
                (lo, hi)
            }
        }
    }

    /// Content y of the view top and the page it falls on, to keep the place on relayout.
    /// With it: whether the page was gone to and is still the current one for that.
    fn anchor(&self) -> (usize, f32, bool) {
        // At the very top: stay at the top (the margin above the first page shows).
        if self.scroll.1 <= 0.5
            && matches!(self.layout, Layout::Continuous | Layout::ContinuousFacing)
        {
            return (0, f32::NEG_INFINITY, false);
        }
        let held = self.held31();
        let p = held.unwrap_or_else(|| self.page_at_quarter());
        let r = self.rects.get(p).copied().unwrap_or([0.0; 4]);
        let frac = if r[3] > 0.0 {
            (self.scroll.1 - r[1]) / r[3]
        } else {
            0.0
        };
        (p, frac, held.is_some())
    }

    /// The page last gone to while the view has not scrolled since.
    fn held31(&self) -> Option<usize> {
        let (p, y) = self.went?;
        let shown = |r: &[f32; 4]| r[1] < y + self.frame[3];
        ((y - self.scroll.1).abs() < 0.01 && self.rects.get(p).is_some_and(shown)).then_some(p)
    }

    fn restore_anchor(&mut self, (p, frac, held): (usize, f32, bool)) {
        if frac == f32::NEG_INFINITY {
            self.scroll.1 = 0.0;
            self.clamp_scroll();
            return;
        }
        if let Some(r) = self.rects.get(p).copied() {
            self.scroll.1 = r[1] + frac * r[3];
            self.clamp_scroll();
            self.went = held.then_some((p, self.scroll.1));
        }
    }

    /// The page shown in single layouts; else the one with the largest part of it in the view,
    /// the first of equals, and the last page at the end of the document (measured on the
    /// reference at 8, 38, 46 and 64 %, round 31).
    pub fn current_page(&self) -> usize {
        if matches!(self.layout, Layout::Single | Layout::Facing) {
            return self.single_page;
        }
        if let Some(p) = self.held31() {
            return p;
        }
        let (_, end) = self.scroll_range_y();
        if end > 0.5 && self.scroll.1 >= end - 0.5 {
            let last = self.rects.len().saturating_sub(1);
            return self.row_of(last).first().copied().unwrap_or(last);
        }
        let (top, bottom) = (
            self.scroll.1,
            self.scroll.1 + self.frame[3] - self.under_bar(),
        );
        let mut best = (0, 0.0);
        for (i, r) in self.rects.iter().enumerate() {
            if r[1] >= bottom {
                break;
            }
            let seen = (r[1] + r[3]).min(bottom) - r[1].max(top);
            if seen > best.1 + 0.5 {
                best = (i, seen);
            }
        }
        best.0
    }

    /// The page a quarter down the view: its place is kept when the pages are laid out again.
    fn page_at_quarter(&self) -> usize {
        if matches!(self.layout, Layout::Single | Layout::Facing) {
            return self.single_page;
        }
        let mid = self.scroll.1 + self.frame[3] * 0.25;
        let mut best = 0;
        for (i, r) in self.rects.iter().enumerate() {
            if r[1] <= mid {
                best = i;
            } else {
                break;
            }
        }
        best
    }

    /// Set the zoom (fraction of 100 %), keeping the view centre.
    pub fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(MIN_ZOOM, MAX_ZOOM);
        let anchor = self.anchor();
        let cx = (self.scroll.0 + self.frame[2] / 2.0) / self.content.0.max(1.0);
        self.fit = Fit::None;
        self.zoom = z;
        self.stale = true;
        self.relayout();
        self.restore_anchor(anchor);
        self.scroll.0 = (cx * self.content.0 - self.frame[2] / 2.0).max(0.0);
        self.clamp_scroll();
        self.cache_reset_lines();
    }

    /// Set the zoom keeping the top left corner of the view (the zoom buttons and slider).
    pub(crate) fn set_zoom_corner(&mut self, z: f32) {
        let left = self.scroll.0 / self.content.0.max(1.0);
        self.set_zoom(z);
        self.scroll.0 = left * self.content.0;
        self.clamp_scroll();
    }

    /// Next zoom step in or out.
    pub fn step_zoom(&mut self, dir: i32) {
        let z = self.zoom;
        // Round 15: the reference also stops at the current fit page / width / visible zooms
        // (60.38 → 66.67 … 125 → 135.10 → 150 → 188.77 → 200 on a letter page).
        let mut steps = ZOOM_STEPS.to_vec();
        steps.extend(
            [
                self.fit_value(Fit::Page),
                self.fit_value(Fit::Width),
                self.visible_value(),
            ]
            .into_iter()
            .flatten(),
        );
        steps.sort_by(f32::total_cmp);
        let next = if dir > 0 {
            steps.iter().copied().find(|s| *s > z * 1.001)
        } else {
            steps.iter().rev().copied().find(|s| *s < z * 0.999)
        };
        if let Some(n) = next {
            self.set_zoom(n);
        }
    }

    /// Follow the window: fit the page or its width.
    pub fn set_fit(&mut self, fit: Fit) {
        let anchor = self.anchor();
        self.fit = fit;
        self.stale = true;
        self.relayout();
        self.restore_anchor(anchor);
        if fit == Fit::Page {
            self.go_to(self.current_page(), None);
        }
        self.cache_reset_lines();
    }

    /// Change the page layout.
    pub fn set_layout(&mut self, layout: Layout) {
        let page = self.current_page();
        self.layout = layout;
        self.single_page = page;
        self.stale = true;
        self.relayout();
        self.go_to(page, None);
    }

    /// Rotate the view by ±90°.
    pub fn rotate(&mut self, clockwise: bool) {
        let page = self.current_page();
        self.rotation = (self.rotation + if clockwise { 90 } else { 270 }) % 360;
        self.update_sizes();
        self.cache.clear();
        self.lru.clear();
        self.relayout();
        self.go_to(page, None);
    }

    fn cache_reset_lines(&mut self) {
        // Hairlines are one device pixel at the zoom they are drawn at: lists are rebuilt.
        self.cache.clear();
        self.lru.clear();
    }

    /// Show page `i` (at `top` points from its top).
    pub fn go_to(&mut self, i: usize, top: Option<f32>) {
        if i >= self.sizes.len() {
            return;
        }
        self.relayout();
        if matches!(self.layout, Layout::Single | Layout::Facing) {
            self.single_page = self.row_of(i).first().copied().unwrap_or(i);
            if self.fit == Fit::Page {
                self.stale = true;
                self.relayout();
            }
        }
        let r = self.rects[i];
        let m = self.margin();
        let y = match top {
            Some(t) => r[1] + t * self.px_per_pt() - m,
            None => r[1] - m,
        };
        self.scroll.1 = y;
        self.clamp_scroll();
        self.went = Some((i, self.scroll.1));
    }

    /// Show page `i` with its top edge at the top of the view (a destination of the document's
    /// own opening action, round 31).
    pub(crate) fn go_to_edge31(&mut self, i: usize) {
        self.go_to(i, None);
        if matches!(self.layout, Layout::Continuous | Layout::ContinuousFacing) {
            self.scroll.1 += self.margin();
            self.clamp_scroll();
        }
    }

    /// Scroll by device pixels; in single layouts scrolling past the end turns the page.
    pub fn scroll_by(&mut self, dx: f32, dy: f32) {
        self.relayout();
        let (lo, hi) = self.scroll_range_y();
        let y = self.scroll.1 + dy;
        if matches!(self.layout, Layout::Single | Layout::Facing) {
            let row = self.row_of(self.single_page);
            if y > hi + 1.0 && dy > 0.0 && self.scroll.1 >= hi - 0.5 {
                let next = row.last().copied().unwrap_or(0) + 1;
                if next < self.sizes.len() {
                    self.go_to(next, None);
                    return;
                }
            } else if y < lo - 1.0 && dy < 0.0 && self.scroll.1 <= lo + 0.5 {
                if let Some(prev) = row.first().copied().filter(|p| *p > 0) {
                    self.go_to(prev - 1, None);
                    let (_, hi) = self.scroll_range_y();
                    self.scroll.1 = hi;
                    return;
                }
            }
        }
        self.scroll.1 = y;
        self.scroll.0 += dx;
        self.clamp_scroll();
    }

    /// Scroll position and content size (device pixels).
    pub fn scroll_state(&self) -> ((f32, f32), (f32, f32)) {
        (self.scroll, self.content)
    }

    /// Height of the scroll bar over the foot of the view: only while the pages are wider
    /// than it, and where the window has one ([`Self::set_bar`]).
    pub(crate) fn under_bar(&self) -> f32 {
        // Pages fitted to the width have only their margins outside.
        if self.bar && self.content.0 - 2.0 * self.margin() > self.frame[2] + 0.5 {
            (13.6 * self.dpi).round()
        } else {
            0.0
        }
    }

    pub(crate) fn set_bar(&mut self, on: bool) {
        self.bar = on;
    }

    pub(crate) fn set_scroll_x(&mut self, x: f32) {
        self.scroll.0 = x;
        self.clamp_scroll();
    }

    /// Set the vertical scroll position (scroll bar drags).
    pub fn set_scroll_y(&mut self, y: f32) {
        self.scroll.1 = y;
        self.clamp_scroll();
    }

    /// Visible range of the vertical scroll (top, bottom) for the scroll bar.
    pub fn scroll_range(&self) -> (f32, f32) {
        self.scroll_range_y()
    }

    /// Page rectangle in window pixels.
    pub fn page_rect(&self, i: usize) -> Option<[f32; 4]> {
        let r = self.rects.get(i)?;
        Some([
            self.frame[0] + r[0] - self.scroll.0,
            self.frame[1] + r[1] - self.scroll.1,
            r[2],
            r[3],
        ])
    }

    /// Page rectangle in window pixels in another pane (`frame`, scrolled to `scroll`) of
    /// the same size as the view.
    pub fn page_rect_at(&self, i: usize, frame: [f32; 4], scroll: (f32, f32)) -> Option<[f32; 4]> {
        let r = self.rects.get(i)?;
        Some([
            frame[0] + r[0] - scroll.0,
            frame[1] + r[1] - scroll.1,
            r[2],
            r[3],
        ])
    }

    /// Pages intersecting another pane (`frame`, scrolled to `scroll`).
    pub fn visible_pages_at(&self, frame: [f32; 4], scroll: (f32, f32)) -> Vec<usize> {
        let [fx, fy, fw, fh] = frame;
        let shown: Vec<usize> = match self.layout {
            Layout::Single | Layout::Facing => self.row_of(self.single_page),
            _ => (0..self.rects.len()).collect(),
        };
        shown
            .into_iter()
            .filter(|&i| {
                self.page_rect_at(i, frame, scroll).is_some_and(|r| {
                    r[1] < fy + fh && r[1] + r[3] > fy && r[0] < fx + fw && r[0] + r[2] > fx
                })
            })
            .collect()
    }

    /// Other panes of a split window (frame, scroll); their pages stay drawn.
    pub fn set_extra_views(&mut self, views: Vec<([f32; 4], (f32, f32))>) {
        self.extra_views = views;
    }

    /// Scroll to `scroll` (switching panes of a split window).
    pub fn set_scroll(&mut self, scroll: (f32, f32)) {
        self.scroll = scroll;
        self.clamp_scroll();
    }

    /// Pages intersecting the view.
    pub fn visible_pages(&self) -> Vec<usize> {
        let [fx, fy, fw, fh] = self.frame;
        let shown: Vec<usize> = match self.layout {
            Layout::Single | Layout::Facing => self.row_of(self.single_page),
            _ => (0..self.rects.len()).collect(),
        };
        shown
            .into_iter()
            .filter(|&i| {
                self.page_rect(i).is_some_and(|r| {
                    r[1] < fy + fh && r[1] + r[3] > fy && r[0] < fx + fw && r[0] + r[2] > fx
                })
            })
            .collect()
    }

    /// Page under a window point, with the point in page points.
    pub fn page_at(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        let s = self.px_per_pt();
        for i in self.visible_pages() {
            let r = self.page_rect(i)?;
            if x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] {
                return Some((i, (x - r[0]) / s, (y - r[1]) / s));
            }
        }
        None
    }

    /// A rectangle of page `i` in the document's page points (left, top, right, bottom) as a
    /// window rectangle (x, y, w, h), with the view's rotation.
    pub fn doc_rect_to_window(&self, i: usize, r: [f32; 4]) -> Option<[f32; 4]> {
        let pr = self.page_rect(i)?;
        let shown = rotate_rect(r, self.rotation, self.unrotated(i));
        let s = self.px_per_pt();
        Some([
            pr[0] + shown[0] * s,
            pr[1] + shown[1] * s,
            (shown[2] - shown[0]) * s,
            (shown[3] - shown[1]) * s,
        ])
    }

    /// The page under a window point and the point in the document's page points.
    pub fn window_to_doc(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        let (i, px, py) = self.page_at(x, y)?;
        let r = self.unrotate_rect(i, [px, py, px, py]);
        Some((i, r[0], r[1]))
    }

    /// Window pixels per document point.
    pub fn scale(&self) -> f32 {
        self.px_per_pt()
    }

    fn render_opts(&self) -> RenderOptions {
        RenderOptions {
            text_as_paths: false,
            min_line: 1.0 / self.px_per_pt().max(0.01),
            annotations: true,
        }
    }

    /// Make sure page `i` is rendered into a display list.
    fn ensure(&mut self, i: usize) -> bool {
        self.ensure_at(i, self.px_per_pt())
    }

    /// [`Self::ensure`] with pictures good to be drawn at `scale`.
    fn ensure_at(&mut self, i: usize, scale: f32) -> bool {
        let held = self.cache.get(&i).map(|r| r.sharp_to);
        if held.is_some_and(|to| to.is_none_or(|to| to > scale * 0.999)) {
            if let Some(p) = self.lru.iter().position(|&k| k == i) {
                self.lru.remove(p);
            }
            self.lru.push_back(i);
            return true;
        }
        if held.is_none() && self.retyped31(i) {
            return true;
        }
        let opts = self.render_opts();
        let page = match self.doc.render_extra(i, opts, self.render_extra(scale)) {
            Ok(p) => p,
            Err(e) => {
                draw_log(&format!("render page {i}: {e}"));
                return false;
            }
        };
        self.cut38 = page.cut.then_some(i).or(self.cut38);
        let list = self.with_text_mark9(i, page.list);
        let list = rotate_list(list, self.rotation);
        let list = self.recolour(list);
        let links = page
            .links
            .into_iter()
            .map(|mut l| {
                l.rect = rotate_rect(l.rect, self.rotation, self.unrotated(i));
                l
            })
            .collect();
        let chars = page
            .chars
            .into_iter()
            .map(|mut c| {
                c.rect = rotate_rect(c.rect, self.rotation, self.unrotated(i));
                let o = rotate_point(c.origin, self.rotation, self.unrotated(i));
                let d = rotate_vec(c.dir, self.rotation);
                c.origin = o;
                c.dir = d;
                c
            })
            .collect();
        self.cache.insert(
            i,
            Rendered {
                list,
                images: page.images,
                sharp_to: page.sharp_to,
                text: crate::reader_typed31::PageText::new(chars),
                typed: self.plain_drawing31(i),
                links,
                paths: false,
            },
        );
        self.lru.retain(|&k| k != i);
        self.lru.push_back(i);
        // At most 48 pages and the cache budget of display lists, text and images (the least
        // recently used go first; the pages on screen are always the most recent). Six pages
        // stay whatever they take, fewer when they hold large pictures (scans zoomed in).
        let shown = (self.visible_pages().len() + 1).min(6);
        while self.lru.len() > 48
            || (self.lru.len() > shown && {
                let bytes = self.cache_bytes();
                bytes > 4 * cache_budget() || (self.lru.len() > 6 && bytes > cache_budget())
            })
        {
            if let Some(old) = self.lru.pop_front() {
                self.cache.remove(&old);
            }
        }
        true
    }

    /// The page as it was before the last key (`reader_typed31`).
    pub(crate) fn take_typed31(&mut self) -> Option<(usize, Rendered)> {
        self.last_typed.take()
    }

    /// Put the page typed in back into the cache as the last one used.
    pub(crate) fn put_typed31(&mut self, i: usize, mut r: Rendered) {
        r.typed = self.plain_drawing31(i);
        self.cache.insert(i, r);
        self.lru.retain(|&k| k != i);
        self.lru.push_back(i);
    }

    /// Pages show in their own colours and orientation.
    pub(crate) fn plain_look31(&self) -> bool {
        self.rotation == 0 && !self.night && self.contrast.is_none() && !self.thin_lines
    }

    /// What a page is drawn with.
    pub(crate) fn look31(&self) -> (RenderOptions, bo_pdfread::RenderExtra) {
        (self.render_opts(), self.render_extra(self.px_per_pt()))
    }

    /// Estimated bytes of the page cache.
    fn cache_bytes(&self) -> usize {
        self.cache
            .values()
            .map(|r| {
                r.list.commands.len() * std::mem::size_of::<Command>()
                    + r.text.len() * std::mem::size_of::<bo_pdfread::TextChar>()
                    + r.images.values().map(|i| i.pixels.len()).sum::<usize>()
            })
            .sum()
    }

    /// Night Mode greys every shown text, outlined text included. `scale`: see
    /// [`bo_pdfread::RenderExtra::picture_scale`].
    fn render_extra(&self, scale: f32) -> bo_pdfread::RenderExtra {
        bo_pdfread::RenderExtra {
            text_color: self
                .contrast
                .map(|c| c.1)
                .or(self.night.then_some(crate::reader_viewx::NIGHT_TEXT)),
            // Sticky notes keep one point per interface pixel whatever the zoom, as the
            // reference reader draws them (16 pt note: 20 px at 125 %, round 10).
            no_zoom: 1.0 / (self.zoom * PT).max(0.01),
            field_tint: self.field_tint,
            plain_widget: self.plain_widget.map(|w| w.1),
            required_tint: self.required_tint,
            print_what: if self.hide_comments {
                bo_pdfread::PrintWhat::Document
            } else {
                bo_pdfread::PrintWhat::default()
            },
            picture_scale: scale,
            ..bo_pdfread::RenderExtra::default()
        }
    }

    fn unrotated(&self, i: usize) -> (f32, f32) {
        let info = self.doc.page_info(i);
        info.map_or((612.0, 792.0), |p| (p.width, p.height))
    }

    /// Re-render page `i` with glyphs as outlines (after the text engine refused a font).
    fn render_paths(&mut self, i: usize, scale: f32) -> bool {
        let mut opts = self.render_opts();
        opts.text_as_paths = true;
        let page = match self.doc.render_extra(i, opts, self.render_extra(scale)) {
            Ok(p) => p,
            Err(e) => {
                draw_log(&format!("render page {i}: {e}"));
                return false;
            }
        };
        let list = self.recolour(rotate_list(page.list, self.rotation));
        if let Some(r) = self.cache.get_mut(&i) {
            r.list = list;
            r.images = page.images;
            r.sharp_to = page.sharp_to;
            r.paths = true;
        }
        true
    }

    /// Bring page images up to date: visible pages first, then neighbours and thumbnails while
    /// within `budget_ms`. Returns true when more work remains (call again next frame).
    pub fn prepare(&mut self, store: &mut dyn PdfStore, budget_ms: u32) -> bool {
        self.relayout();
        let start = std::time::Instant::now();
        let scale = self.px_per_pt();
        let mut visible = self.visible_pages();
        for &(frame, scroll) in &self.extra_views {
            for i in self.visible_pages_at(frame, scroll) {
                if !visible.contains(&i) {
                    visible.push(i);
                }
            }
        }
        let mut more = false;
        let mut wanted: Vec<usize> = visible.clone();
        // Neighbours for smooth scrolling (one each way keeps memory near the reference's).
        if let (Some(&lo), Some(&hi)) = (visible.iter().min(), visible.iter().max()) {
            // One page ahead in the scroll direction keeps scrolling smooth with one page
            // image less than one each way (8 MB at 107 % on Letter; round 8).
            let n = neighbours();
            let y = self.scroll.1;
            if (y - self.prepared_y).abs() > 0.5 {
                self.scrolled_up = y < self.prepared_y;
                self.prepared_y = y;
            }
            let (next, prev) = match n {
                0 => (false, false),
                1 => (true, false),
                2 => (true, true),
                _ => (!self.scrolled_up, self.scrolled_up),
            };
            if next && hi + 1 < self.sizes.len() {
                wanted.push(hi + 1);
            }
            if prev && lo >= 1 {
                wanted.push(lo - 1);
            }
        }
        for (n, &i) in wanted.iter().enumerate() {
            let crop = self.crop_for(i, scale);
            let covered = match (crop, self.crops.get(&i)) {
                (None, None) => true,
                (Some(_), Some(have)) => self.visible_part(i).is_none_or(|v| {
                    v[0] >= have[0]
                        && v[1] >= have[1]
                        && v[0] + v[2] <= have[0] + have[2]
                        && v[1] + v[3] <= have[1] + have[3]
                }),
                _ => false,
            };
            let fresh = covered
                && self
                    .drawn
                    .get(&i)
                    .is_some_and(|&(s, g)| (s - scale).abs() < 1e-4 && g == self.generation[i]);
            if fresh {
                continue;
            }
            if n >= visible.len() && start.elapsed().as_millis() > u128::from(budget_ms) {
                more = true;
                break;
            }
            // A neighbour waits for its large pictures (decoded aside) instead of holding the
            // frame.
            if n >= visible.len()
                && !self.cache.contains_key(&i)
                && self.doc.pictures_pending(i, scale)
            {
                more = true;
                continue;
            }
            if !self.ensure(i) {
                continue;
            }
            let band = self.bands.remove(&i);
            let same_scale = self
                .drawn
                .get(&i)
                .is_some_and(|&(s, _)| (s - scale).abs() < 1e-4);
            let same_crop = crop == self.crops.get(&i).copied();
            let drawn = match (crop, band) {
                (_, Some(b)) if same_scale && same_crop => self.draw_band(store, i, scale, b, crop),
                (None, _) => self.draw(store, i, i, scale),
                (Some(c), _) => self.draw_part(store, i, scale, c),
            };
            if let Err(e) = &drawn {
                draw_log(&format!("draw page {i}: {e}"));
            }
            if drawn.is_ok() {
                self.drawn.insert(i, (scale, self.generation[i]));
                self.note_drawn38(i);
                match crop {
                    Some(c) => self.crops.insert(i, c),
                    None => self.crops.remove(&i),
                };
            }
        }
        // Print preview.
        if let Some((i, s)) = self.preview_wanted.take() {
            if i < self.sizes.len()
                && !self.has_preview(i, s)
                && self.ensure_at(i, s)
                && self.draw(store, PREVIEW_KEY, i, s).is_ok()
            {
                self.preview_drawn = Some((i, s, self.generation[i]));
            }
        }
        // Print preview pages of the sheet shown.
        let previews = std::mem::take(&mut self.previews_wanted);
        if self.previews_drawn.len() < previews.len() {
            self.previews_drawn.resize(previews.len(), None);
        }
        for (k, &(i, s)) in previews.iter().enumerate() {
            let fresh = i < self.sizes.len()
                && self.previews_drawn[k].is_some_and(|(p, ds, g)| {
                    p == i && (ds - s).abs() < 1e-4 && g == self.generation[i]
                });
            if fresh || i >= self.sizes.len() {
                continue;
            }
            let key = PREVIEW_KEY + 1 + k;
            let done = match self.preview_print {
                Some(look) => self.draw_printed(store, key, i, s, look),
                None => self.ensure_at(i, s) && self.draw(store, key, i, s).is_ok(),
            };
            if done {
                self.previews_drawn[k] = Some((i, s, self.generation[i]));
            }
        }
        // Thumbnails.
        let thumbs = std::mem::take(&mut self.thumbs_wanted);
        for &(i, s) in &thumbs {
            let key = THUMB_KEY + i;
            let fresh = self
                .drawn
                .get(&key)
                .is_some_and(|&(ds, g)| (ds - s).abs() < 1e-4 && g == self.generation[i]);
            if fresh {
                continue;
            }
            if start.elapsed().as_millis() > u128::from(budget_ms) {
                more = true;
                break;
            }
            if self.ensure_at(i, s) && self.draw(store, key, i, s).is_ok() {
                self.drawn.insert(key, (s, self.generation[i]));
                self.note_drawn38(i);
            }
        }
        // Forget page images far from the view.
        let keep: Vec<usize> = wanted;
        let drop: Vec<usize> = self
            .drawn
            .keys()
            .copied()
            .filter(|k| *k < THUMB_KEY && !keep.contains(k))
            .collect();
        for k in drop {
            store.remove(k);
            self.drawn.remove(&k);
            self.crops.remove(&k);
        }
        // Of many thumbnails the ones farthest from those in sight.
        let mut old: Vec<usize> = self
            .drawn
            .keys()
            .copied()
            .filter(|k| *k >= THUMB_KEY)
            .collect();
        if old.len() > 200 {
            let (lo, hi) = thumbs
                .iter()
                .fold((usize::MAX, 0), |(a, b), t| (a.min(t.0), b.max(t.0)));
            old.sort_by_key(|k| {
                let i = k - THUMB_KEY;
                std::cmp::Reverse(lo.saturating_sub(i).max(i.saturating_sub(hi)))
            });
            for k in old.into_iter().take(100) {
                store.remove(k);
                self.drawn.remove(&k);
            }
        }
        more
    }

    /// Pages held as display lists (round 14 tests: a new fitted zoom rebuilds them).
    pub fn cached_lists(&self) -> usize {
        self.cache.len()
    }

    /// Every image key this view has in the store (pages, thumbnails, previews), so a closed
    /// tab frees them (BlueReader round 14).
    pub fn stored_keys(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.drawn.keys().copied().collect();
        if self.preview_drawn.is_some() {
            v.push(PREVIEW_KEY);
        }
        v.extend(
            self.previews_drawn
                .iter()
                .enumerate()
                .filter(|(_, d)| d.is_some())
                .map(|(k, _)| PREVIEW_KEY + 1 + k),
        );
        v
    }

    /// Ask for the print preview's page images this frame: `(page, scale)` drawn under keys
    /// [`PREVIEW_KEY`] + 1 + their position.
    pub fn want_previews(&mut self, wanted: &[(usize, f32)]) {
        self.previews(wanted, None);
    }

    /// The same for the Print dialog: pages drawn as they print, so without the highlight of
    /// form fields and annotations that do not print, and with the parts chosen.
    pub(crate) fn want_printed(
        &mut self,
        wanted: &[(usize, f32)],
        look: (bo_pdfread::PrintWhat, bool),
    ) {
        self.previews(wanted, Some(look));
    }

    fn previews(&mut self, wanted: &[(usize, f32)], look: Option<(bo_pdfread::PrintWhat, bool)>) {
        self.previews_wanted = wanted.to_vec();
        if self.preview_print != look {
            self.preview_print = look;
            // Stored images stay listed (to be freed) but are out of date.
            for d in self.previews_drawn.iter_mut().flatten() {
                d.2 = u64::MAX;
            }
        }
    }

    /// Draw page `i` as it prints under `key`.
    fn draw_printed(
        &mut self,
        store: &mut dyn PdfStore,
        key: usize,
        i: usize,
        scale: f32,
        (print_what, overprint): (bo_pdfread::PrintWhat, bool),
    ) -> bool {
        let extra = bo_pdfread::RenderExtra {
            printing: true,
            print_what,
            overprint,
            picture_scale: scale,
            ..bo_pdfread::RenderExtra::default()
        };
        // Glyphs as outlines when the text engine refuses a font.
        [false, true].into_iter().any(|paths| {
            let mut opts = self.render_opts();
            opts.text_as_paths |= paths;
            self.doc.render_extra(i, opts, extra).is_ok_and(|p| {
                let list = rotate_list(p.list, self.rotation);
                store
                    .update(key, &list, self.doc.fonts(), &p.images, scale)
                    .is_ok()
            })
        })
    }

    /// Whether preview image `k` (key [`PREVIEW_KEY`] + 1 + `k`) shows page `i` at `scale`
    /// (BlueReader round 13: the Loupe and Magnifier draw from it).
    pub fn preview_ready(&self, k: usize, i: usize, scale: f32) -> bool {
        self.previews_drawn
            .get(k)
            .copied()
            .flatten()
            .is_some_and(|(p, s, g)| {
                p == i && (s - scale).abs() < 1e-4 && self.generation.get(i) == Some(&g)
            })
    }

    /// Ask for the preview image of page `i` at `scale` (key [`PREVIEW_KEY`]) this frame.
    pub fn want_preview(&mut self, i: usize, scale: f32) {
        self.preview_wanted = Some((i, scale));
    }

    /// Whether the preview image shows page `i` at `scale`.
    pub fn has_preview(&self, i: usize, scale: f32) -> bool {
        self.preview_drawn
            .is_some_and(|(p, s, g)| p == i && (s - scale).abs() < 1e-4 && g == self.generation[i])
    }

    /// The part of page `i` in the view (device pixels from the page's corner).
    fn visible_part(&self, i: usize) -> Option<[f32; 4]> {
        let r = self.page_rect(i)?;
        let f = self.frame;
        let x0 = (f[0].max(r[0]) - r[0]).max(0.0);
        let y0 = (f[1].max(r[1]) - r[1]).max(0.0);
        let x1 = (f[0] + f[2]).min(r[0] + r[2]) - r[0];
        let y1 = (f[1] + f[3]).min(r[1] + r[3]) - r[1];
        (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
    }

    /// For a page too large to draw whole at `scale`: the part to draw, the view's part grown
    /// by half a view each way.
    fn crop_for(&self, i: usize, scale: f32) -> Option<[f32; 4]> {
        let (w, h) = self.sizes.get(i).map(|s| (s.0 * scale, s.1 * scale))?;
        if w <= MAX_IMAGE_SIDE && h <= MAX_IMAGE_SIDE && w * h <= MAX_IMAGE_AREA {
            return None;
        }
        let v = self
            .visible_part(i)
            .unwrap_or([0.0, 0.0, self.frame[2], self.frame[3]]);
        let (mx, my) = ((self.frame[2] / 2.0).round(), (self.frame[3] / 2.0).round());
        let x0 = (v[0] - mx).max(0.0).floor();
        let y0 = (v[1] - my).max(0.0).floor();
        let x1 = (v[0] + v[2] + mx).min(w.floor());
        let y1 = (v[1] + v[3] + my).min(h.floor());
        Some([x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)])
    }

    /// Where image `key`'s top-left corner lies on its page (device pixels): the drawn part
    /// of a page too large to draw whole, else (0, 0).
    pub fn image_offset(&self, key: usize) -> (f32, f32) {
        self.crops.get(&key).map_or((0.0, 0.0), |c| (c[0], c[1]))
    }

    /// Draw part `c` (device pixels) of page `i` as its image.
    fn draw_part(
        &mut self,
        store: &mut dyn PdfStore,
        i: usize,
        scale: f32,
        c: [f32; 4],
    ) -> Result<(), String> {
        let r = self.cache.get(&i).ok_or("not rendered")?;
        let mut commands = Vec::with_capacity(r.list.commands.len() + 2);
        commands.push(Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, -c[0] / scale, -c[1] / scale],
        });
        commands.extend(r.list.commands.iter().cloned());
        commands.push(Command::PopTransform);
        let part = PageList {
            width: c[2] / scale,
            height: c[3] / scale,
            commands,
        };
        store.update(i, &part, self.doc.fonts(), &r.images, scale)
    }

    fn draw_band(
        &mut self,
        store: &mut dyn PdfStore,
        i: usize,
        scale: f32,
        b: [f32; 4],
        crop: Option<[f32; 4]>,
    ) -> Result<(), String> {
        let r = self.cache.get(&i).ok_or("not rendered")?;
        // The image is the page, or the `crop` part of it (device pixels).
        let c = crop.unwrap_or([
            0.0,
            0.0,
            (r.list.width * scale).ceil(),
            (r.list.height * scale).ceil(),
        ]);
        let x0 = (b[0] * scale - 2.0 - c[0]).floor().clamp(0.0, c[2]);
        let y0 = (b[1] * scale - 2.0 - c[1]).floor().clamp(0.0, c[3]);
        let x1 = (b[2] * scale + 2.0 - c[0]).ceil().clamp(0.0, c[2]);
        let y1 = (b[3] * scale + 2.0 - c[1]).ceil().clamp(0.0, c[3]);
        if x1 <= x0 || y1 <= y0 {
            return Ok(());
        }
        let band = [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32];
        if crop.is_none() {
            return store.update_band(i, &r.list, self.doc.fonts(), &r.images, scale, band);
        }
        let mut commands = vec![Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, -c[0] / scale, -c[1] / scale],
        }];
        // Only what the band shows (a page of a thousand lines changes one).
        let top = (c[1] + y0) / scale;
        crate::reader_typed31::in_band(&r.list, top, (c[1] + y1) / scale, &mut commands);
        commands.push(Command::PopTransform);
        let part = PageList {
            width: c[2] / scale,
            height: c[3] / scale,
            commands,
        };
        store.update_band(i, &part, self.doc.fonts(), &r.images, scale, band)
    }

    fn draw(
        &mut self,
        store: &mut dyn PdfStore,
        key: usize,
        i: usize,
        scale: f32,
    ) -> Result<(), String> {
        let r = self.cache.get(&i).ok_or("not rendered")?;
        let first = store.update(key, &r.list, self.doc.fonts(), &r.images, scale);
        if first.is_ok() || r.paths {
            return first;
        }
        // The text engine refused a font: draw the glyphs as outlines.
        if !self.render_paths(i, scale) {
            return first;
        }
        let r = self.cache.get(&i).ok_or("not rendered")?;
        store.update(key, &r.list, self.doc.fonts(), &r.images, scale)
    }

    /// Whether page image `key` is ready at the current scale.
    pub fn has_image(&self, key: usize) -> bool {
        self.drawn.contains_key(&key)
    }

    /// Ask for the thumbnail of page `i` at `scale` device pixels per point this frame.
    pub fn want_thumb(&mut self, i: usize, scale: f32) {
        self.thumbs_wanted.push((i, scale));
    }

    /// Text layer of a rendered page.
    pub fn text(&mut self, i: usize) -> Option<&TextLayer> {
        if !self.ensure(i) {
            return None;
        }
        self.text_if_ready(i)
    }

    /// Text layer if the page is already rendered.
    pub fn text_if_ready(&self, i: usize) -> Option<&TextLayer> {
        self.cache.get(&i).map(|r| r.text.layer())
    }

    /// Link at a point of page `i` (page points).
    pub fn link_at(&self, i: usize, x: f32, y: f32) -> Option<LinkTarget> {
        let r = self.cache.get(&i)?;
        r.links
            .iter()
            .find(|l| x >= l.rect[0] && x <= l.rect[2] && y >= l.rect[1] && y <= l.rect[3])
            .map(|l| l.target.clone())
    }

    /// The selection.
    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// Set or clear the selection.
    pub fn set_selection(&mut self, s: Option<Selection>) {
        self.selection = s;
    }

    /// Selected text.
    pub fn selected_text(&self) -> Option<String> {
        let s = self.selection?;
        let t = self.cache.get(&s.page)?;
        Some(t.text.layer().slice(s.a, s.b))
    }

    /// Selection rectangles in page points.
    pub fn selection_rects(&self) -> Vec<[f32; 4]> {
        let Some(s) = self.selection else {
            return Vec::new();
        };
        self.cache
            .get(&s.page)
            .map(|r| r.text.layer().rects(s.a, s.b))
            .unwrap_or_default()
    }

    /// Find `query` in every page; returns the number of hits and shows the first one after
    /// the current page.
    pub fn find(&mut self, query: &str, match_case: bool, whole_word: bool) -> usize {
        self.find_start(query, match_case, whole_word);
        while self.search_step(std::time::Duration::from_secs(3600)) {}
        self.hits.len()
    }

    /// Searches from now on find "Nguyễn" for "nguyen", or do not.
    pub fn set_ignore_marks(&mut self, on: bool) {
        self.ignore_marks = on;
    }

    /// Start finding `query`: pages are read from the current page on until the first hit is
    /// shown (or `FIRST_BUDGET` passes); [`ReaderView::search_step`] reads the rest, a slice
    /// at a time, so a long document stays responsive. Pages read for the search are not kept
    /// in the page cache (the pages on screen stay drawn).
    pub fn find_start(&mut self, query: &str, match_case: bool, whole_word: bool) {
        const FIRST_BUDGET: std::time::Duration = std::time::Duration::from_millis(250);
        self.hits.clear();
        self.current_hit = None;
        self.search = None;
        if query.trim().is_empty() {
            return;
        }
        self.search = Some(SearchJob {
            query: query.to_owned(),
            match_case,
            whole_word,
            ignore_marks: self.ignore_marks,
            start: self.current_page(),
            done: 0,
            // The index has the words as they are written.
            without: if self.ignore_marks {
                Vec::new()
            } else {
                self.ruled_out30(query)
            },
        });
        self.last_read30 = 0;
        let t0 = std::time::Instant::now();
        while self.current_hit.is_none() && t0.elapsed() < FIRST_BUDGET {
            if !self.search_step(std::time::Duration::ZERO) {
                break;
            }
        }
    }

    /// Pages the document's own index keeps out of a search for `query`.
    fn ruled_out30(&self, query: &str) -> Vec<Option<u64>> {
        self.doc.embedded_index().map_or_else(Vec::new, |x| {
            let may = x.pages_with(query);
            (0..may.len())
                .map(|i| x.mark(i).filter(|_| !may[i]))
                .collect()
        })
    }

    /// The words of page `i` for an index.
    pub(crate) fn page_words30(&mut self, i: usize) -> std::collections::BTreeSet<String> {
        self.page_text(i).map(|t| t.words()).unwrap_or_default()
    }

    /// Pages the last search read.
    #[cfg(test)]
    pub(crate) fn pages_read30(&self) -> usize {
        self.last_read30
    }

    /// Whether a search is still reading pages.
    pub fn searching(&self) -> bool {
        self.search.is_some()
    }

    /// Search progress: pages read and page count.
    pub fn search_progress(&self) -> Option<(usize, usize)> {
        self.search.as_ref().map(|j| (j.done, self.sizes.len()))
    }

    /// Read pages of the running search for about `budget` (at least one page); `true` while
    /// pages remain.
    pub fn search_step(&mut self, budget: std::time::Duration) -> bool {
        let t0 = std::time::Instant::now();
        let n = self.sizes.len();
        loop {
            let Some(job) = self.search.as_ref() else {
                return false;
            };
            if job.done >= n {
                self.search = None;
                return false;
            }
            let page = (job.start + job.done) % n;
            let (query, case, whole) = (job.query.clone(), job.match_case, job.whole_word);
            let marks = job.ignore_marks;
            // Not there by the index, and the page is still the one it was made from.
            let skip = job.without.get(page).copied().flatten();
            let skip = skip.is_some_and(|m| m == self.doc.page_mark(page));
            let found: Vec<(usize, usize)> = match self.cache.get(&page) {
                _ if skip => Vec::new(),
                Some(r) => r.text.layer().find_with(&query, case, whole, marks),
                None => self
                    .page_text(page)
                    .map_or_else(Vec::new, |t| t.find_with(&query, case, whole, marks)),
            };
            if let Some(j) = self.search.as_mut() {
                j.done += 1;
                self.last_read30 += usize::from(!skip);
            }
            if !found.is_empty() {
                // Hits stay in page order; pages before the start come last in search order
                // but first in the list.
                let at = self.hits.partition_point(|h| h.page < page);
                let k = found.len();
                self.hits
                    .splice(at..at, found.into_iter().map(|(a, b)| Hit { page, a, b }));
                match self.current_hit {
                    Some(c) if c >= at => self.current_hit = Some(c + k),
                    Some(_) => {}
                    None => self.show_hit(at),
                }
            }
            if t0.elapsed() >= budget {
                return self.search.is_some();
            }
        }
    }

    /// Text of page `i` (rotated like the view) without keeping it in the page cache.
    fn page_text(&mut self, i: usize) -> Option<TextLayer> {
        let opts = self.render_opts();
        // The pictures of a scan take a hundred times as long as its text.
        let extra = self.render_extra(-1.0);
        let page = self.doc.render_extra(i, opts, extra).ok()?;
        let chars = page
            .chars
            .into_iter()
            .map(|mut c| {
                c.rect = rotate_rect(c.rect, self.rotation, self.unrotated(i));
                c.origin = rotate_point(c.origin, self.rotation, self.unrotated(i));
                c.dir = rotate_vec(c.dir, self.rotation);
                c
            })
            .collect();
        Some(TextLayer::new(chars))
    }

    /// Search hits.
    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// Index of the current hit.
    pub fn current_hit(&self) -> Option<usize> {
        self.current_hit
    }

    /// Move to the next (`forward`) or previous hit.
    pub fn next_hit(&mut self, forward: bool) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len();
        let k = match self.current_hit {
            Some(k) if forward => (k + 1) % n,
            Some(k) => (k + n - 1) % n,
            None => 0,
        };
        self.show_hit(k);
    }

    fn show_hit(&mut self, k: usize) {
        let Some(h) = self.hits.get(k).copied() else {
            return;
        };
        self.current_hit = Some(k);
        // The hit's page text (a search does not keep the pages it reads).
        self.ensure(h.page);
        self.selection = Some(Selection {
            page: h.page,
            a: h.a,
            b: h.b,
        });
        let rect = self
            .cache
            .get(&h.page)
            .and_then(|r| r.text.layer().rects(h.a, h.b).first().copied());
        // Bring the hit into view, in the middle (the reference).
        let visible = self.page_rect(h.page).is_some_and(|pr| {
            rect.is_some_and(|r| {
                let s = self.px_per_pt();
                let y = pr[1] + r[1] * s;
                y > self.frame[1] + 20.0 && y < self.frame[1] + self.frame[3] - 40.0
            })
        });
        if !visible {
            let top = rect.map(|r| (r[1] - self.frame[3] / self.px_per_pt() / 2.0).max(0.0));
            self.go_to(h.page, top);
        }
    }

    /// The document is drawn anew with another layer shown; what was found stays.
    pub(crate) fn layer_shown37(&mut self) {
        let kept = (
            std::mem::take(&mut self.hits),
            self.current_hit,
            self.selection,
        );
        self.document_changed();
        (self.hits, self.current_hit, self.selection) = kept;
    }

    /// Clear search hits.
    pub fn clear_hits(&mut self) {
        self.hits.clear();
        self.current_hit = None;
        self.search = None;
    }

    /// Hit rectangles on page `i` (page points); the current hit flagged.
    pub fn hit_rects(&self, i: usize) -> Vec<([f32; 4], bool)> {
        let Some(r) = self.cache.get(&i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (k, h) in self.hits.iter().enumerate() {
            // Nothing is marked where a hidden layer has the words.
            let chars = r.text.layer().chars().get(h.a..=h.b);
            let veiled = || chars.is_some_and(|c| c.iter().any(|c| c.veil.is_some()));
            if h.page == i && !veiled() {
                for rect in r.text.layer().rects(h.a, h.b) {
                    out.push((rect, self.current_hit == Some(k)));
                }
            }
        }
        out
    }

    /// Page `i` changed only inside `r` (page points): read it again and draw that band of
    /// its image again (the whole page when it is not drawn yet or the view is rotated).
    pub fn invalidate_band(&mut self, i: usize, r: [f32; 4]) {
        let drawn = self.drawn.contains_key(&i);
        let last = self.cache.remove(&i).filter(|r| r.typed.is_some());
        self.lru.retain(|&k| k != i);
        self.invalidate_page(i);
        self.last_typed = last.map(|r| (i, r));
        if drawn && self.rotation == 0 && !self.night && self.contrast.is_none() {
            let b = self.bands.entry(i).or_insert(r);
            *b = [
                b[0].min(r[0]),
                b[1].min(r[1]),
                b[2].max(r[2]),
                b[3].max(r[3]),
            ];
        }
    }

    /// The field drawn without the tint.
    #[cfg(test)]
    pub(crate) fn plain33(&self) -> Option<(usize, (u32, u16))> {
        self.plain_widget
    }

    /// What changes when page `i` is to be drawn again.
    #[cfg(test)]
    pub(crate) fn stamp33(&self, i: usize) -> (Option<u64>, bool) {
        (self.generation.get(i).copied(), self.bands.contains_key(&i))
    }

    /// Form fields changed in these places (page, box in page points): only they are drawn
    /// again, and the other pages stay as they are.
    pub(crate) fn fields_changed31(&mut self, places: &[(usize, [f32; 4])]) {
        for &(i, r) in places {
            // An image that waits for another change is not to be patched.
            let waits = !self.bands.contains_key(&i)
                && self.drawn.get(&i).map(|d| d.1) != self.generation.get(i).copied();
            if waits {
                self.invalidate_page(i);
            } else {
                self.invalidate_band(i, r);
            }
        }
        // Places in a page's text may have moved with what is written in its fields.
        let on = |p: usize| places.iter().any(|x| x.0 == p);
        if self.selection.is_some_and(|s| on(s.page)) {
            self.selection = None;
        }
        if self.hits.iter().any(|h| on(h.page)) {
            self.hits.clear();
            self.current_hit = None;
        }
    }

    /// The page's content changed (a comment was added): draw it again.
    pub fn invalidate_page(&mut self, i: usize) {
        // Out of the recently used list too: a page changed at every keystroke (BlueEditor's
        // typing) otherwise filled the list with itself until the cache dropped it on render.
        if self.cache.remove(&i).is_some() {
            self.lru.retain(|&k| k != i);
        }
        self.last_typed = None;
        if let Some(g) = self.generation.get_mut(i) {
            *g += 1;
        }
    }

    /// Rotate a page-point rectangle of page `i` back to the document's own orientation.
    pub fn unrotate_rect(&self, i: usize, r: [f32; 4]) -> [f32; 4] {
        let (w, h) = self.unrotated(i);
        let back = (360 - self.rotation) % 360;
        // The shown size is the rotated one; rotating back uses the shown size.
        let shown = if self.rotation % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        };
        rotate_rect(r, back, shown)
    }

    /// The document's pages changed (inserted, deleted, moved, rotated, content edited, undo):
    /// forget every rendered page and lay out again.
    pub fn document_changed(&mut self) {
        self.doc.same_pages(&[]);
        self.changed_but37(&HashSet::new());
    }

    /// An edit changed the document: pages that look the same keep their images.
    pub(crate) fn edited37(&mut self) {
        let mut shown: Vec<usize> = self.drawn.keys().map(|k| k % THUMB_KEY).collect();
        shown.sort_unstable();
        shown.dedup();
        // The document tells what changed since it was last asked: an image drawn in between
        // shows neither that state nor, after an undo, the one now.
        shown.retain(|&i| {
            !self.drawn_since38.contains(&i)
                && self
                    .infos
                    .get(i)
                    .is_some_and(|p| p.as_ref() == self.doc.page_info(i))
        });
        let same = self.doc.same_pages(&shown);
        self.changed_but37(&same);
    }

    fn note_drawn38(&mut self, i: usize) {
        if self.doc.change_waits() {
            self.drawn_since38.insert(i);
        }
    }

    fn changed_but37(&mut self, same: &HashSet<usize>) {
        let n = self.doc.page_count();
        self.drawn_since38.clear();
        self.cache.clear();
        self.last_typed = None;
        self.lru.clear();
        self.drawn.retain(|k, _| same.contains(&(k % THUMB_KEY)));
        let g = self.generation.iter().copied().max().unwrap_or(0) + 1;
        self.generation.resize(n, g);
        for (i, old) in self.generation.iter_mut().enumerate() {
            if !same.contains(&i) {
                *old = g;
            }
        }
        self.selection = None;
        self.hits.clear();
        self.current_hit = None;
        self.single_page = self.single_page.min(n.saturating_sub(1));
        self.update_sizes();
        self.relayout();
        self.clamp_scroll();
    }

    /// Night Mode: pages drawn with inverted lightness (every page is drawn again).
    pub fn set_night(&mut self, on: bool) {
        if self.night == on {
            return;
        }
        self.night = on;
        self.cache.clear();
        self.lru.clear();
        for g in &mut self.generation {
            *g += 1;
        }
    }

    /// The page in the colours of Night Mode or high contrast.
    fn recolour(&self, mut list: PageList) -> PageList {
        if self.thin_lines {
            let hair = 1.0 / self.px_per_pt().max(0.01);
            crate::reader_viewx::thin_list24(&mut list, hair);
        }
        match self.contrast {
            Some(c) => crate::reader_viewx::contrast_list(list, c),
            None if self.night => crate::reader_viewx::night_list(list),
            None => list,
        }
    }

    /// High contrast: pages with the sheet and the text in these colours (`None`: their own).
    pub fn set_contrast(&mut self, colors: Option<(bo_render::Rgba, bo_render::Rgba)>) {
        if self.contrast != colors {
            self.contrast = colors;
            self.redraw_pages();
        }
    }

    /// The colours of high contrast in use.
    pub fn contrast(&self) -> Option<(bo_render::Rgba, bo_render::Rgba)> {
        self.contrast
    }

    /// Tint of fields that have to be filled in (`None`: that of the others).
    pub fn set_required_tint(&mut self, tint: Option<bo_render::Rgba>) {
        if self.required_tint != tint {
            self.required_tint = tint;
            self.redraw_pages();
        }
    }

    pub(crate) fn redraw_pages(&mut self) {
        self.cache.clear();
        self.lru.clear();
        for g in &mut self.generation {
            *g += 1;
        }
    }

    /// The part of page `i` with something on it (page points as shown: left, top, right,
    /// bottom), looked up in a small picture of the page; `None` for an empty page.
    pub(crate) fn visible_part24(&mut self, i: usize) -> Option<[f32; 4]> {
        const SCALE: f32 = 0.5;
        if !self.ensure(i) {
            return None;
        }
        let mut list = self.cache.get(&i)?.list.clone();
        for c in &mut list.commands {
            // A picture counts as its whole box.
            if let Command::Image { x, y, w, h, .. } = *c {
                *c = Command::FillRect {
                    x,
                    y,
                    w,
                    h,
                    color: bo_render::Rgba(0, 0, 0, 255),
                };
            }
        }
        let pm = bo_raster::render_page(&list, self.doc.fonts(), SCALE).ok()?;
        let w = pm.width().max(1) as usize;
        let paper = pm.pixels().first().copied()?;
        let mut r = [usize::MAX, usize::MAX, 0, 0];
        for (k, px) in pm.pixels().iter().enumerate() {
            if *px != paper {
                let (x, y) = (k % w, k / w);
                r = [r[0].min(x), r[1].min(y), r[2].max(x + 1), r[3].max(y + 1)];
            }
        }
        (r[2] > 0).then(|| r.map(|v| v as f32 / SCALE))
    }

    /// Form fields drawn on `tint` (Highlight Fields) or as they are; pages are drawn again.
    pub fn set_field_tint(&mut self, tint: Option<bo_render::Rgba>) {
        if self.field_tint == tint {
            return;
        }
        self.field_tint = tint;
        self.cache.clear();
        self.lru.clear();
        for g in &mut self.generation {
            *g += 1;
        }
    }

    /// The widget (page, number) drawn without the tint; its page is drawn again.
    pub(crate) fn set_plain_widget(&mut self, w: Option<(usize, (u32, u16))>) {
        let was = std::mem::replace(&mut self.plain_widget, w);
        if was != w && self.field_tint.is_some() {
            for (page, _) in was.into_iter().chain(w) {
                self.invalidate_page(page);
            }
        }
    }

    /// The form field tint in use.
    pub fn field_tint(&self) -> Option<bo_render::Rgba> {
        self.field_tint
    }

    /// Whether Night Mode is on.
    pub fn night(&self) -> bool {
        self.night
    }

    /// Facing layouts show the first page alone (a cover) or pair it with the second.
    pub fn set_cover(&mut self, on: bool) {
        if self.cover != on {
            let anchor = self.anchor();
            self.cover = on;
            self.stale = true;
            self.relayout();
            self.restore_anchor(anchor);
        }
    }

    /// Reverse View: the pages of a spread right to left.
    pub fn set_reverse(&mut self, on: bool) {
        if self.reverse != on {
            self.reverse = on;
            self.stale = true;
            self.relayout();
        }
    }

    /// Whether spreads read right to left.
    pub fn reverse(&self) -> bool {
        self.reverse
    }

    /// Whether facing layouts show the first page alone.
    pub fn cover(&self) -> bool {
        self.cover
    }

    /// Whether the document was changed.
    pub fn modified(&self) -> bool {
        self.doc.modified()
    }
}

/// Wrap a page's commands in a rotation (clockwise degrees), swapping its size.
fn rotate_list(list: PageList, rotation: u16) -> PageList {
    if rotation == 0 {
        return list;
    }
    let (w, h) = (list.width, list.height);
    let m = match rotation {
        90 => [0.0, 1.0, -1.0, 0.0, h, 0.0],
        180 => [-1.0, 0.0, 0.0, -1.0, w, h],
        _ => [0.0, -1.0, 1.0, 0.0, 0.0, w],
    };
    let mut commands = Vec::with_capacity(list.commands.len() + 2);
    commands.push(Command::PushTransform { m });
    commands.extend(list.commands);
    commands.push(Command::PopTransform);
    let (nw, nh) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
    PageList {
        width: nw,
        height: nh,
        commands,
    }
}

fn rotate_point(p: [f32; 2], rotation: u16, (w, h): (f32, f32)) -> [f32; 2] {
    match rotation {
        90 => [h - p[1], p[0]],
        180 => [w - p[0], h - p[1]],
        270 => [p[1], w - p[0]],
        _ => p,
    }
}

fn rotate_vec(d: [f32; 2], rotation: u16) -> [f32; 2] {
    match rotation {
        90 => [-d[1], d[0]],
        180 => [-d[0], -d[1]],
        270 => [d[1], -d[0]],
        _ => d,
    }
}

fn rotate_rect(r: [f32; 4], rotation: u16, size: (f32, f32)) -> [f32; 4] {
    let a = rotate_point([r[0], r[1]], rotation, size);
    let b = rotate_point([r[2], r[3]], rotation, size);
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

/// Highlight colours of search hits and selections over page images.
pub const HIT: Rgba = Rgba(255, 214, 0, 110);
/// The current search hit.
pub const HIT_CURRENT: Rgba = Rgba(255, 140, 0, 130);
/// Selected text.
pub const SELECTION: Rgba = Rgba(0, 97, 158, 79);

/// `BLUEOFFICE_DRAW_LOG=<file>`: append page render / draw failures (diagnostics).
fn draw_log(line: &str) {
    if let Ok(path) = std::env::var("BLUEOFFICE_DRAW_LOG") {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn page_cache_stays_within_its_budget() {
        let doc = PdfDocument::open(crate::reader_tests::pdf(60), bo_pdfread::standard_fonts())
            .expect("pdf");
        let mut v = ReaderView::new(doc);
        for i in 0..60 {
            assert!(v.ensure(i));
        }
        assert!(v.cache.len() <= 48);
        assert!(v.cache_bytes() <= CACHE_BYTES || v.cache.len() <= 6);
        // The most recent pages stay.
        assert!(v.cache.contains_key(&59) && !v.cache.contains_key(&0));
    }

    /// Letter pages scanned at 300 dots per inch: 33 MB each at full size.
    fn scan(pages: usize) -> Vec<u8> {
        let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
        let mut out = format!(
            "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type \
             /Pages /Kids [{}] /Count {pages} >>\nendobj\n",
            kids.join(" ")
        );
        for i in 0..pages {
            let n = 3 + 3 * i;
            let draw = "q 612 0 0 792 0 0 cm /S Do Q";
            out += &format!(
                "{n} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /XObject << /S {} 0 R >> >> >>\nendobj\n{} 0 obj\n<< /Length {} \
                 >>\nstream\n{draw}\nendstream\nendobj\n{} 0 obj\n<< /Type /XObject /Subtype \
                 /Image /Width 2550 /Height 3300 /BitsPerComponent 1 /ColorSpace /DeviceGray \
                 /Length 4 >>\nstream\nscan\nendstream\nendobj\n",
                n + 1,
                n + 2,
                n + 1,
                draw.len(),
                n + 2
            );
        }
        out += &format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\n%%EOF\n",
            3 + 3 * pages
        );
        out.into_bytes()
    }

    #[test]
    fn scans_are_held_at_the_size_shown() {
        let doc = PdfDocument::open(scan(8), bo_pdfread::standard_fonts()).expect("pdf");
        let mut v = ReaderView::new(doc);
        v.set_frame([0.0, 0.0, 1000.0, 800.0], 1.0);
        v.set_zoom(1.0);
        let width = |v: &ReaderView, i: usize| {
            let images = &v.cache.get(&i).expect("page").images;
            images.values().next().expect("picture").width
        };
        // A thumbnail of a page not seen yet comes small, and larger once the page is shown.
        assert!(v.ensure_at(0, 0.2));
        assert_eq!(width(&v, 0), 128);
        for i in 0..8 {
            assert!(v.ensure(i));
            assert_eq!(width(&v, i), 850, "816 are shown");
        }
        assert!(v.cache.len() <= 6 && v.cache_bytes() < 24 << 20);
        // A thumbnail takes what is there.
        assert!(v.ensure_at(7, 0.2));
        assert_eq!(width(&v, 7), 850);
        // Zoomed in every pixel is there, and only for the pages in sight.
        v.set_zoom(4.0);
        for i in 0..4 {
            assert!(v.ensure(i));
            assert_eq!(width(&v, i), 2550);
        }
        assert!(v.cache.len() <= 3, "{}", v.cache.len());
        // Reading the text decodes no picture.
        assert!(v.page_text(6).is_some() && !v.cache.contains_key(&6));
    }
}
