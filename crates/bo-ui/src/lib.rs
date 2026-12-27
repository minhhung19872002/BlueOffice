//! Self-drawn user interface of BlueOffice, shared by every platform (ADR-0018).
//!
//! This crate holds the interface state and logic only. A platform host turns OS events into
//! [`Input`], keeps page images in a [`PageStore`] (GPU bitmaps on Windows, canvases on the web),
//! measures text with [`TextMeasure`] and paints frames through a [`Painter`]. Editing goes
//! straight to the in-process [`bo_engine::Engine`]; nothing is serialised.
#![forbid(unsafe_code)]

mod backstage;
mod catalog;
mod commands;
mod design_gallery;
mod dialog;
mod doc_addrgrid16;
mod doc_backstage6;
mod doc_borders;
mod doc_comments;
mod doc_design;
mod doc_find;
mod doc_fmtpane21;
mod doc_fontpal16;
mod doc_forms;
mod doc_goto;
mod doc_grouppop16;
mod doc_ink27;
mod doc_linegal28;
mod doc_model3d17;
mod doc_outline;
mod doc_quick12;
mod doc_r3_menus;
mod doc_r3_ui;
mod doc_r4_fit;
mod doc_r4_menus;
mod doc_reveal;
mod doc_review16;
mod doc_ribbon21;
mod doc_scale18;
mod doc_scale19;
mod doc_spacing15;
mod doc_speech16;
mod doc_table;
mod doc_tabs7;
mod doc_templates6;
mod doc_thes16;
mod doc_thumbs22;
mod doc_tiles;
mod doc_tips;
mod doc_tools;
mod doc_view;
mod doc_wizard16;
mod doc_wm14;
mod editor_access31;
mod editor_action28;
mod editor_actions;
#[cfg(test)]
mod editor_actions_tests;
mod editor_alt20;
mod editor_area20;
mod editor_arrange;
#[cfg(test)]
mod editor_arrange_tests;
mod editor_ask29;
mod editor_backstage;
mod editor_bsprops12;
#[cfg(test)]
mod editor_buttons31_tests;
mod editor_calc14;
mod editor_check18;
#[cfg(test)]
mod editor_check18_tests;
mod editor_clip31;
mod editor_close;
#[cfg(test)]
mod editor_close_tests;
mod editor_colors17;
#[cfg(test)]
mod editor_combine31_tests;
mod editor_combine9;
mod editor_comment;
#[cfg(test)]
mod editor_comment_tests;
mod editor_conv9;
mod editor_conv9b;
mod editor_convert;
mod editor_crop9;
mod editor_design;
#[cfg(test)]
mod editor_design_tests;
mod editor_dialogs31;
mod editor_dlg8;
#[cfg(test)]
mod editor_dlg8_tests;
mod editor_dlg8b;
mod editor_draw38;
mod editor_edit;
mod editor_edit10;
mod editor_fields11;
mod editor_fields12;
mod editor_fields31;
mod editor_file7;
mod editor_files35;
mod editor_five;
#[cfg(test)]
mod editor_five_tests;
mod editor_folio29;
mod editor_follow33;
mod editor_form8;
mod editor_format;
mod editor_format16;
#[cfg(test)]
mod editor_format16_tests;
#[cfg(test)]
mod editor_format_tests;
mod editor_frames11;
mod editor_icons;
mod editor_import37;
mod editor_index28;
mod editor_index29;
mod editor_index30;
mod editor_join8;
mod editor_layer34;
mod editor_layers36;
mod editor_look18;
mod editor_marks27;
mod editor_measure12;
mod editor_menus26;
mod editor_more;
mod editor_more2;
#[cfg(test)]
mod editor_more_tests;
mod editor_multi17;
#[cfg(test)]
mod editor_multi17_tests;
mod editor_multi28;
#[cfg(test)]
mod editor_multi28_tests;
mod editor_objtext;
#[cfg(test)]
mod editor_objtext_tests;
mod editor_ocr39;
mod editor_opt10;
mod editor_org9;
mod editor_organize;
#[cfg(test)]
mod editor_organize5_tests;
mod editor_pagenum9;
mod editor_pages5;
mod editor_pages9;
mod editor_panes31;
mod editor_policies36;
mod editor_portfolio;
mod editor_preflight20;
#[cfg(test)]
mod editor_preflight20_tests;
mod editor_prot10;
mod editor_r14;
mod editor_rail30;
mod editor_rearrange17;
#[cfg(test)]
mod editor_redraw37_tests;
mod editor_refs35;
mod editor_replace33;
mod editor_report20;
mod editor_rot8;
#[cfg(test)]
mod editor_round10_tests;
#[cfg(test)]
mod editor_round7_tests;
#[cfg(test)]
mod editor_round9_tests;
mod editor_run29;
mod editor_scan36;
mod editor_scan38;
mod editor_selhi9;
mod editor_setup20;
mod editor_shapes11;
mod editor_share11;
mod editor_sign;
mod editor_split38;
mod editor_stamps12;
mod editor_suspect39;
mod editor_tags20;
#[cfg(test)]
mod editor_tags20_tests;
#[cfg(test)]
mod editor_tests;
mod editor_textbox;
mod editor_thumbs31;
mod editor_tint31;
mod editor_tools;
#[cfg(test)]
mod editor_tools_tests;
mod editor_trans7;
mod editor_tree20;
mod editor_types36;
mod editor_typewriter;
#[cfg(test)]
mod editor_typing31_tests;
mod editor_window;
mod filejobs28;
mod heard31;
mod icons;
mod input;
mod nav_pane;
mod pdf_facts29;
pub mod pdf_ids25;
mod pdf_index28;
pub mod pdf_looks32;
mod pdf_window;
mod popup;
mod reader_icons;
mod reader_icons18;
mod reader_impose;
mod reader_ink15;
mod reader_print;
#[cfg(test)]
mod reader_tests;
mod reader_typed31;
mod reader_view;
mod reader_viewx;
mod reader_window;
mod ribbon;
mod ruler;
mod sheet_cut;
mod sheet_ribbon;
mod sheet_view;
mod sheet_window;
mod shell;
mod slide_anim_pane;
mod slide_bgpane;
mod slide_comments;
mod slide_pickers;
mod slide_reveal;
mod slide_ribbon;
mod slide_show;
mod slide_textures22;
mod slide_view;
mod slide_window;
mod spell_pane;
mod spin_box;
mod strings;
mod symbol_grid;
mod table_grid;
mod theme;
mod thesaurus10;
mod titlebar;

pub use backstage::{Backstage, FileAction};
pub use dialog::{Dialog, DialogButton, DialogKind};
pub use doc_view::{DocView, PageSlot, CANVAS_BG};
pub use editor_replace33::{safe_file_name, safe_file_names};
pub use editor_window::{EditTool, EditorWindow};
pub use icons::{parse_path, IconColors, Icons};
pub use input::{Input, Key, Mods};
pub use pdf_window::PdfWindow;
pub use popup::{set_keyboard_cues, split_access_key, Choice, Menu, MenuItem, MenuLook};
pub use reader_impose::{
    plan as print_plan, plan_fitted as print_plan_fitted, BookletSides, Duplex, PageOrder,
    Placement, PlanOptions, PrintLayout, Sheet,
};
pub use reader_print::{
    black_white, parse_pages, Orientation, Paper, PaperAnswer, PrintAction, PrintColor,
    PrintDialog, PrintScaling, PrintSettings,
};
pub use reader_view::{Fit, Layout, PdfStore, ReaderView, THUMB_KEY};
pub use reader_window::recover38::UnsavedDoc;
pub use reader_window::{AccessItem, AccessRole, AccessText};
pub use reader_window::{Panel, ReaderRequest, ReaderWindow, Tool};
pub use ribbon::{Ribbon, RibbonHit};
pub use ruler::Ruler;
pub use sheet_cut::{CutEnd, CutLink, CutPlace};
pub use sheet_view::{CellFormat, GridBand, GridMove, GridRing, GridStore, SheetView, Stats};
pub use sheet_window::{PaintHash, SheetJob, SheetWindow};
pub use shell::{DocWindow, FileDetails, OutMail, PrintJob, Request};
pub use slide_view::{Focus, SlideView, ViewMode, SLIDE_CANVAS};
pub use slide_window::{FileRequest as SlideFileRequest, SlidePrintJob};
pub use slide_window::{InsertFile, SlideWindow, WindowRequest};
pub use strings::Strings;
pub use theme::{parse_color, Theme};
pub use titlebar::{NcHit, TitleBar};

use bo_render::{PageList, PathSeg, Rgba};

/// Page images kept by a backend, one per page index.
pub trait PageStore {
    /// Bring page `index` up to date with `list` at `scale` device pixels per point (fonts and
    /// pictures come from `engine`). `band` (left, top, width, height in device pixels) limits
    /// the redraw to the part that changed since the image was last drawn at the same scale;
    /// `None` redraws the whole page.
    fn update(
        &mut self,
        index: usize,
        list: &PageList,
        engine: &bo_engine::Engine,
        scale: f32,
        band: Option<[u32; 4]>,
    ) -> Result<(), String>;

    /// Forget the image of page `index`.
    fn remove(&mut self, index: usize);

    /// Bring image `index` up to date with a slide show layer `list` drawn on a transparent
    /// background (shapes that animate over the slide). Backends without transparent images
    /// draw it as a page.
    fn update_layer(
        &mut self,
        index: usize,
        list: &PageList,
        engine: &bo_engine::Engine,
        scale: f32,
    ) -> Result<(), String> {
        self.update(index, list, engine, scale, None)
    }
}

/// Interface text style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size in device pixels.
    pub size: f32,
    /// Semibold.
    pub bold: bool,
}

/// A font for previews (style gallery, font list): family, size in device pixels, weight
/// (400 regular, 700 bold), italic and underline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Font<'a> {
    /// Family name.
    pub family: &'a str,
    /// Size in device pixels.
    pub size: f32,
    /// OpenType weight.
    pub weight: u16,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
}

impl Font<'_> {
    fn as_style(&self) -> TextStyle {
        TextStyle {
            size: self.size,
            bold: self.weight >= 600,
        }
    }
}

/// Text measurement by the platform's text engine (DirectWrite, canvas `measureText`, …).
pub trait TextMeasure {
    /// Width and height in device pixels of `text` in `style`.
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32);
    /// Width and height of `text` in `font` (backends without font choice use the UI font).
    fn measure_font(&self, text: &str, font: &Font<'_>) -> (f32, f32) {
        self.measure(text, font.as_style())
    }
}

/// Drawing of one frame, in device pixels.
pub trait Painter {
    /// Fill the whole frame.
    fn clear(&mut self, color: Rgba);
    /// Fill a rectangle.
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba);
    /// Draw the stored image of page `index` 1:1 with its top-left corner at (`x`, `y`).
    fn page(&mut self, index: usize, x: i32, y: i32);
    /// Draw text with its layout box's top-left corner at (`x`, `y`).
    fn text(&mut self, text: &str, x: f32, y: f32, style: TextStyle, color: Rgba);
    /// Draw text in `font` (backends without font choice use the UI font).
    fn text_font(&mut self, text: &str, x: f32, y: f32, font: &Font<'_>, color: Rgba) {
        self.text(text, x, y, font.as_style(), color);
    }
    /// Fill and / or stroke (round caps and joins) a path.
    fn path(&mut self, segs: &[PathSeg], fill: Option<Rgba>, stroke: Option<(Rgba, f32)>);
    /// Restrict drawing to a rectangle until [`Painter::pop_clip`].
    fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32);
    /// Undo the last [`Painter::push_clip`].
    fn pop_clip(&mut self);
    /// Draw the `src` part (device pixels of the stored image) of page `index` into `dest`
    /// (scaled when the sizes differ) at `opacity` 0–1, for slide show transitions and
    /// effects. Backends without scaling or opacity draw it 1:1, clipped, when mostly opaque.
    fn page_part(&mut self, index: usize, src: [f32; 4], dest: [f32; 4], opacity: f32) {
        if opacity >= 0.5 {
            self.push_clip(dest[0], dest[1], dest[2], dest[3]);
            self.page(index, (dest[0] - src[0]) as i32, (dest[1] - src[1]) as i32);
            self.pop_clip();
        }
    }
    /// Draw like [`Painter::page_part`], turned `degrees` clockwise about the centre of `dest`
    /// (slide show spin, Morph). Backends without rotation draw it unturned.
    fn page_part_rotated(
        &mut self,
        index: usize,
        src: [f32; 4],
        dest: [f32; 4],
        opacity: f32,
        degrees: f32,
    ) {
        let _ = degrees;
        self.page_part(index, src, dest, opacity);
    }
    /// Show what follows, until [`Painter::pop_mask`], through `mask` stretched over `rect`
    /// (soft-edged slide transitions). `false` (the default): this backend has no masks, the
    /// caller draws parts and must not call `pop_mask`.
    fn push_mask(&mut self, rect: [f32; 4], mask: &bo_raster::soft_edge::AlphaMask) -> bool {
        let _ = (rect, mask);
        false
    }
    /// End the mask of a [`Painter::push_mask`] that returned `true`.
    fn pop_mask(&mut self) {}
    /// Start cached layer `id` over `rect` (x, y, width, height) showing content `key`.
    /// `true`: the backend's image of the layer still shows `key` and was drawn, so the
    /// caller skips painting; `false`: paint the layer, then call [`Painter::layer_end`].
    /// Backends without layers paint directly (the default).
    fn layer_begin(&mut self, id: usize, rect: [f32; 4], key: u64) -> bool {
        let _ = (id, rect, key);
        false
    }
    /// End the layer started by [`Painter::layer_begin`] (its image goes on the frame).
    fn layer_end(&mut self, id: usize) {
        let _ = id;
    }
    /// Document content (page images, paper, their marks) follows until `raw_colours(false)`:
    /// a painter that recolours the window for a skin (BlueReader's dark skin) draws it with
    /// its own colours. Calls nest; other painters ignore them.
    fn raw_colours(&mut self, on: bool) {
        let _ = on;
    }
    /// Interface text drawn until `gray_text(false)` is antialiased in grayscale (no ClearType
    /// colour fringes), as the reference draws its rulers' numbers. Others ignore it.
    fn gray_text(&mut self, on: bool) {
        let _ = on;
    }
    /// Draw picture `id` the host registered (BlueDoc round 18: window thumbnails of Insert ›
    /// Screenshot) scaled into `dest` (x, y, width, height). Backends without pictures skip it.
    fn image(&mut self, id: u64, dest: [f32; 4]) {
        let _ = (id, dest);
    }
}
