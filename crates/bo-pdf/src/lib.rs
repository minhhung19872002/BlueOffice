//! Display list → PDF.
//!
//! Fonts are embedded as `CIDFontType2` (TrueType outlines) with `Identity-H`
//! encoding, subsetted with `subsetter`. A `ToUnicode` CMap built from the
//! glyph clusters keeps the text searchable and copyable.
//! Reference: ISO 32000-1:2008 §9.7 (Composite fonts), §9.10.3 (ToUnicode).
//!
//! [`write_pdf_with_options`] adds PDF/A level B conformance (ISO 19005-1/-2/-3),
//! the logical structure of tagged PDF (§14.7–14.8), bookmarks (§12.3.3) and
//! associated files.
#![forbid(unsafe_code)]

mod icc;
mod options;
pub mod probe;
mod tags;
mod xmp;

pub use icc::{srgb_profile, SRGB_DESCRIPTION};
pub use options::{
    Attachment, Bookmark, ExportChoices, LinkTarget, PdfA, PdfDate, PdfLink, PdfOptions, Role,
    StructKid, StructNode,
};
pub use tags::{auto_grid, auto_paragraphs};

use bo_render::{Command, DisplayList, GradientStop, ImageSource, Paint, PathSeg, Rgba, Stroke};
use bo_text::{FaceId, FontManager};
use pdf_writer::types::{
    ActionType, AnnotationFlags, AnnotationType, AssociationKind, CidFontType, ColorSpaceOperand,
    FontFlags, FunctionShadingType, LineCapStyle, LineJoinStyle, MaskType, OutputIntentSubtype,
    PageMode, PaintType, SystemInfo, TilingType, UnicodeCmap,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::{BTreeMap, HashMap};

/// PDF export errors.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    /// Subsetting the font with the given face id failed.
    #[error("font subsetting failed for face {0}: {1}")]
    Subset(u32, String),
    /// The requested PDF/A part cannot hold the requested content.
    #[error("PDF/A: {0}")]
    Conformance(String),
}

/// Metadata written to the document information dictionary.
#[derive(Debug, Clone, Default)]
pub struct PdfMeta {
    /// `/Title` entry.
    pub title: Option<String>,
}

/// Producer written to `/Producer` and `pdf:Producer`.
const PRODUCER: &str = "BlueOffice";

struct FontUse {
    remapper: subsetter::GlyphRemapper,
    /// (original glyph id, text) → CID. A glyph drawn for different text (a base letter
    /// alone and as the first glyph of a decomposed "ế", one glyph for two code points)
    /// gets one CID per text, so the `ToUnicode` CMap maps every CID to exactly one string
    /// (ISO 32000-1 §9.10.3); the `CIDToGIDMap` stream (§9.7.4.2) points the CIDs at the
    /// subset glyphs.
    cids: HashMap<(u16, String), u16>,
    /// CID → (original glyph id, text); CID 0 is `.notdef`.
    cid_list: Vec<(u16, String)>,
    font_ref: Ref,
}

impl FontUse {
    fn new() -> Self {
        let mut remapper = subsetter::GlyphRemapper::new();
        remapper.remap(0); // .notdef must stay glyph 0
                           // CID 0 stays unmapped (a reader shows it as missing): even a `.notdef` glyph
                           // without text (a mark after a missing letter) gets a CID of its own.
        FontUse {
            remapper,
            cids: HashMap::new(),
            cid_list: vec![(0, String::new())],
            font_ref: Ref::new(1),
        }
    }

    fn cid(&mut self, gid: u16, text: &str) -> u16 {
        if let Some(c) = self.cids.get(&(gid, text.to_owned())) {
            return *c;
        }
        self.remapper.remap(gid);
        let c = u16::try_from(self.cid_list.len()).unwrap_or(u16::MAX);
        self.cids.insert((gid, text.to_owned()), c);
        self.cid_list.push((gid, text.to_owned()));
        c
    }

    fn cid_of(&self, gid: u16, text: &str) -> u16 {
        self.cids.get(&(gid, text.to_owned())).copied().unwrap_or(0)
    }
}

/// The text each glyph of a run stands for: the first glyph of a cluster carries the
/// whole cluster (a ligature "ffi", a base letter with its marks "ế"), the other glyphs
/// of the cluster carry nothing. A cluster ends at the next larger cluster start of the
/// run, so right-to-left runs (descending clusters) map correctly too.
///
/// A Latin / Greek / Cyrillic cluster drawn as a letter and its marks, one glyph per
/// character of its canonical decomposition (Unicode §3.7), maps glyph by glyph to that
/// decomposition instead: every reader then reads it (in decomposed form) without
/// ActualText.
fn glyph_texts(text: &str, glyphs: &[bo_render::Glyph]) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    let mut starts: Vec<usize> = glyphs.iter().map(|g| g.3 as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut out: Vec<String> = Vec::with_capacity(glyphs.len());
    let mut i = 0;
    while i < glyphs.len() {
        let start = glyphs[i].3 as usize;
        let n = glyphs[i..]
            .iter()
            .take_while(|g| g.3 as usize == start)
            .count();
        let end = starts
            .iter()
            .copied()
            .find(|&c| c > start)
            .unwrap_or(text.len());
        let cluster = text.get(start..end.max(start)).unwrap_or("");
        let simple = cluster
            .chars()
            .all(|c| matches!(c as u32, 0..=0x058F | 0x1D00..=0x1EFF));
        let parts: Vec<char> = if n > 1 && simple {
            cluster.nfd().collect()
        } else {
            Vec::new()
        };
        if parts.len() == n {
            out.extend(parts.iter().map(char::to_string));
        } else {
            out.push(cluster.to_owned());
            out.extend(std::iter::repeat_n(String::new(), n - 1));
        }
        i += n;
    }
    out
}

/// A URI as 7-bit ASCII (ISO 32000-1 §12.6.4.7): bytes outside the printable
/// ASCII range are percent-encoded as UTF-8 (RFC 3986 §2.1).
fn ascii_uri(u: &str) -> String {
    let mut out = String::with_capacity(u.len());
    for b in u.bytes() {
        if b.is_ascii_graphic() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn compress(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// Write the display list as a PDF document.
pub fn write_pdf(
    list: &DisplayList,
    fonts: &FontManager,
    meta: &PdfMeta,
) -> Result<Vec<u8>, PdfError> {
    write_pdf_with_images(list, fonts, meta, &BTreeMap::<String, Vec<u8>>::new())
}

/// Write the display list as PDF, embedding the PNG/JPEG bytes that `Image`
/// commands reference by id.
pub fn write_pdf_with_images(
    list: &DisplayList,
    fonts: &FontManager,
    meta: &PdfMeta,
    images: &dyn ImageSource,
) -> Result<Vec<u8>, PdfError> {
    write_pdf_with_options(list, fonts, meta, images, &PdfOptions::default())
}

/// Write the display list as PDF with the PDF/A, structure, bookmark and
/// attachment choices of `opts`.
#[allow(clippy::too_many_lines)]
pub fn write_pdf_with_options(
    list: &DisplayList,
    fonts: &FontManager,
    meta: &PdfMeta,
    images: &dyn ImageSource,
    opts: &PdfOptions,
) -> Result<Vec<u8>, PdfError> {
    if let Some(a) = opts.pdfa {
        if !opts.attachments.is_empty() && !a.allows_attachments() {
            // ISO 19005-1 §6.1.11 forbids embedded files; ISO 19005-2 §6.8 allows
            // only PDF/A files.
            return Err(PdfError::Conformance(format!(
                "PDF/A-{}b cannot embed the source file; use PDF/A-3b",
                a.part()
            )));
        }
    }
    let pdfa = opts.pdfa;
    // ISO 19005-1 §6.4: no transparency in PDF/A-1 — it is flattened over white.
    let flatten = pdfa == Some(PdfA::A1b);
    let mut pdf = Pdf::new();
    // ISO 19005-1 is based on PDF 1.4.
    if flatten {
        pdf.set_version(1, 4);
    }
    let mut next = 1;
    let mut alloc = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let catalog_id = alloc();
    let pages_id = alloc();
    let info_id = alloc();

    // Pass 1: collect glyph usage per face.
    let mut uses: HashMap<u32, FontUse> = HashMap::new();
    let mut face_order: Vec<u32> = Vec::new();
    for page in &list.pages {
        for cmd in &page.commands {
            if let Command::Glyphs {
                face, text, glyphs, ..
            } = cmd
            {
                let u = uses.entry(*face).or_insert_with(|| {
                    face_order.push(*face);
                    FontUse::new()
                });
                for (g, s) in glyphs.iter().zip(glyph_texts(text, glyphs)) {
                    u.cid(g.0, &s);
                }
            }
        }
    }
    for f in &face_order {
        uses.get_mut(f).expect("face registered").font_ref = alloc();
    }
    let prepared = opts
        .structure
        .as_ref()
        .map(|n| tags::prepare(n, list, &mut alloc));
    let mut id_hash = IdHash::new();

    // Pages.
    let mut page_ids = Vec::new();
    let mut image_refs: HashMap<String, Option<Ref>> = HashMap::new();
    let mut alpha_refs: BTreeMap<u8, Ref> = BTreeMap::new();
    let mut multiply_ref: Option<Ref> = None;
    let no_marks = Vec::new();
    // Link annotations (ISO 32000-1 §12.5.6.5), written once every page has its id.
    let mut annots: Vec<(Ref, &PdfLink, f32)> = Vec::new();
    for (page_index, page) in list.pages.iter().enumerate() {
        let page_id = alloc();
        let content_id = alloc();
        page_ids.push(page_id);
        let h = page.height;
        let mut c = Content::new();
        let mut used_fonts: Vec<u32> = Vec::new();
        let mut res = PageRes {
            flatten,
            ..PageRes::default()
        };
        let mut pending: Vec<PendingShading> = Vec::new();
        let mut patterns: Vec<PendingPattern> = Vec::new();
        let mut marker = prepared
            .as_ref()
            .map(|p| tags::Marker::new(p.marks.get(page_index).unwrap_or(&no_marks)));
        for (cmd_index, cmd) in page.commands.iter().enumerate() {
            if let Some(m) = marker.as_mut() {
                m.before(&mut c, cmd_index);
            }
            match cmd {
                Command::FillRect {
                    x,
                    y,
                    w,
                    h: rh,
                    color,
                } => {
                    let color = res.mix(*color, false);
                    set_fill(&mut c, color);
                    c.rect(*x, h - y - rh, *w, *rh);
                    c.fill_nonzero();
                }
                Command::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    width,
                    color,
                    dash,
                } => {
                    let clear = color.3 < 255;
                    if clear {
                        c.save_state();
                        use_alpha(&mut c, &mut res, color.3);
                    }
                    let color = res.mix(*color, false);
                    c.set_stroke_rgb(
                        f32::from(color.0) / 255.0,
                        f32::from(color.1) / 255.0,
                        f32::from(color.2) / 255.0,
                    );
                    c.set_line_width(*width);
                    if let Some([on, off]) = dash {
                        c.set_dash_pattern([*on, *off], 0.0);
                    }
                    c.move_to(*x1, h - y1);
                    c.line_to(*x2, h - y2);
                    c.stroke();
                    if dash.is_some() {
                        c.set_dash_pattern([], 0.0);
                    }
                    if clear {
                        c.restore_state();
                    }
                }
                Command::Glyphs {
                    face,
                    size,
                    x,
                    y,
                    color,
                    text,
                    glyphs,
                } => {
                    let u = &uses[face];
                    if !used_fonts.contains(face) {
                        used_fonts.push(*face);
                    }
                    c.save_state();
                    use_alpha(&mut c, &mut res, color.3);
                    set_fill(&mut c, res.mix(*color, true));
                    c.begin_text();
                    let name = format!("F{face}");
                    c.set_font(Name(name.as_bytes()), *size);
                    let texts = glyph_texts(text, glyphs);
                    let mut span_open = false;
                    for (i, (g, t)) in glyphs.iter().zip(&texts).enumerate() {
                        let new = u.cid_of(g.0, t);
                        // A cluster of several glyphs (a letter with its marks drawn as
                        // separate glyphs) also gets its text as ActualText (ISO 32000-1
                        // §14.9.4), for readers that skip CIDs mapped to no text.
                        // PDF/A leaves `.notdef` glyphs out: their text stays as ActualText.
                        let more = glyphs.get(i + 1).is_some_and(|n| n.3 == g.3)
                            && texts.get(i + 1).is_some_and(String::is_empty);
                        let skipped = pdfa.is_some() && g.0 == 0;
                        if !t.is_empty() && (more || skipped) && !span_open {
                            c.begin_marked_content_with_properties(Name(b"Span"))
                                .properties()
                                .actual_text(TextStr(t.as_str()));
                            span_open = true;
                        }
                        // ISO 19005-2 §6.2.11.8: no references to the .notdef glyph.
                        if !skipped {
                            c.set_text_matrix([1.0, 0.0, 0.0, 1.0, x + g.1, h - (y + g.2)]);
                            c.show(Str(&new.to_be_bytes()));
                        }
                        if span_open && !more {
                            c.end_marked_content();
                            span_open = false;
                        }
                    }
                    c.end_text();
                    c.restore_state();
                }
                Command::PushClip { x, y, w, h: rh } => {
                    c.save_state();
                    res.groups.push(1.0);
                    c.rect(*x, h - y - rh, *w, *rh);
                    c.clip_nonzero();
                    c.end_path();
                }
                Command::PopClip
                | Command::PopTransform
                | Command::PopOpacity
                | Command::PopGroup => {
                    res.groups.pop();
                    c.restore_state();
                }
                Command::PushTransform { m } => {
                    c.save_state();
                    res.groups.push(1.0);
                    c.transform(flip_matrix(*m, h));
                }
                Command::PushClipPath { segs } => {
                    c.save_state();
                    res.groups.push(1.0);
                    emit_path(&mut c, segs, h);
                    c.clip_nonzero();
                    c.end_path();
                }
                Command::PushOpacity { alpha } => {
                    c.save_state();
                    let a = alpha.clamp(0.0, 1.0);
                    res.groups.push(a);
                    use_alpha(&mut c, &mut res, (a * 255.0).round() as u8);
                }
                // ISO 32000-1 §11.3.5.2: a highlighter multiplies with what is below (not in
                // PDF/A-1, ISO 19005-1 §6.4). Other groups (soft masks and blend modes of read
                // PDFs) are written as plain content.
                Command::PushGroup { blend, .. } => {
                    c.save_state();
                    res.groups.push(1.0);
                    if *blend == Some(bo_render::BlendMode::Multiply) && !flatten {
                        res.multiply = true;
                        c.set_parameters(Name(MULTIPLY));
                    }
                }
                Command::FillPattern {
                    x,
                    y,
                    w,
                    h: rh,
                    tile,
                    fg,
                    bg,
                    paper: true,
                } => {
                    let key = (*tile, res.mix(*fg, true), res.mix(*bg, true));
                    let n = patterns
                        .iter()
                        .position(|p| p.key == key)
                        .unwrap_or_else(|| {
                            patterns.push(PendingPattern { id: alloc(), key });
                            patterns.len() - 1
                        });
                    c.save_state();
                    use_alpha(&mut c, &mut res, 255);
                    // The ground of an opaque pattern is one area: tiles of it show their joints.
                    if key.1 .3 == 255 && key.2 .3 == 255 {
                        set_fill(&mut c, key.2);
                        c.rect(*x, h - y - rh, *w, *rh);
                        c.fill_nonzero();
                    }
                    c.set_fill_color_space(ColorSpaceOperand::Pattern);
                    c.set_fill_pattern([], Name(format!("P{n}").as_bytes()));
                    c.rect(*x, h - y - rh, *w, *rh);
                    c.fill_nonzero();
                    c.restore_state();
                }
                // §17.18.78: the export keeps a shading pattern's mixed colour (the preceding
                // `FillRect`); the reference's 1/600" tiles read as that mix.
                Command::FillPattern { .. } => {}
                Command::BlurPath { .. } if flatten => {
                    // ISO 19005-1 §6.4: soft masks are not allowed; soft shadows and
                    // glows are left out of PDF/A-1 files.
                }
                Command::BlurPath {
                    segs,
                    color,
                    radius,
                    spread,
                } => {
                    // PDF has no blur filter: the blurred shape is rasterised as a soft
                    // mask (ISO 32000-1, §11.6.5.3 SMask) of a 1 × 1 image of its colour.
                    let Some(m) = bo_raster::blur_mask(segs, *radius, *spread, BLUR_PX_PER_PT)
                    else {
                        continue;
                    };
                    let id = alloc();
                    write_soft_image(&mut pdf, &mut alloc, id, *color, &m);
                    let name = format!("Im{}", id.get());
                    res.images.push((name.clone(), id));
                    emit_image(&mut c, &name, [m.x, m.y, m.w, m.h], None, 0.0, h);
                }
                Command::Path { segs, fill, stroke } => {
                    emit_vector_path(
                        &mut c,
                        &mut res,
                        &mut pending,
                        &mut alloc,
                        segs,
                        fill.as_ref(),
                        stroke.as_ref(),
                        h,
                    );
                }
                Command::Image {
                    x,
                    y,
                    w,
                    h: ih,
                    image,
                    crop,
                    rotation,
                } => {
                    // PDF/A-1: pictures under an opacity group are flattened per opacity.
                    let group = if flatten {
                        (res.group_alpha() * 255.0).round() as u8
                    } else {
                        255
                    };
                    let key = if group == 255 {
                        image.clone()
                    } else {
                        format!("{image}\u{0}{group}")
                    };
                    let r = if let Some(r) = image_refs.get(&key) {
                        *r
                    } else {
                        // Derived ids (`media#fx:…`) resolve to the adjusted picture (CORE-PIC-001).
                        let r = bo_raster::picfx::resolve(images, image)
                            .and_then(|b| {
                                let img = load_image(&b)?;
                                Some(if pdfa.is_some() {
                                    conform_image(img, &b, flatten, group)
                                } else {
                                    img
                                })
                            })
                            .map(|img| {
                                let id = alloc();
                                write_image(&mut pdf, &mut alloc, id, &img);
                                id
                            });
                        image_refs.insert(key, r);
                        r
                    };
                    let Some(r) = r else {
                        // Missing image: light grey placeholder.
                        set_fill(&mut c, Rgba(220, 220, 220, 255));
                        c.rect(*x, h - y - ih, *w, *ih);
                        c.fill_nonzero();
                        continue;
                    };
                    let name = format!("Im{}", r.get());
                    if !res.images.iter().any(|(n, _)| *n == name) {
                        res.images.push((name.clone(), r));
                    }
                    emit_image(&mut c, &name, [*x, *y, *w, *ih], *crop, *rotation, h);
                }
            }
        }
        for s in &pending {
            write_shading(&mut pdf, &mut alloc, s);
        }
        for p in &patterns {
            write_pattern(&mut pdf, p, h);
        }
        for a in &res.alphas {
            if !alpha_refs.contains_key(a) {
                let id = alloc();
                let v = f32::from(*a) / 255.0;
                pdf.ext_graphics(id).non_stroking_alpha(v).stroking_alpha(v);
                alpha_refs.insert(*a, id);
            }
        }
        if res.multiply && multiply_ref.is_none() {
            let id = alloc();
            pdf.ext_graphics(id)
                .blend_mode(pdf_writer::types::BlendMode::Multiply);
            multiply_ref = Some(id);
        }
        if let Some(m) = marker.as_mut() {
            m.close(&mut c);
        }
        let raw = c.finish();
        id_hash.update(&raw);
        let data = compress(&raw);
        pdf.stream(content_id, &data).filter(Filter::FlateDecode);
        let first_annot = annots.len();
        for l in opts.links.iter().filter(|l| l.page == page_index) {
            let ok = match &l.target {
                LinkTarget::Uri(u) => !u.is_empty(),
                LinkTarget::Page(p) => *p < list.pages.len(),
            };
            if ok && l.rect.iter().all(|v| v.is_finite()) && l.rect[2] > 0.0 && l.rect[3] > 0.0 {
                annots.push((alloc(), l, page.height));
            }
        }
        let mut p = pdf.page(page_id);
        p.media_box(Rect::new(0.0, 0.0, page.width, page.height));
        p.parent(pages_id);
        p.contents(content_id);
        if annots.len() > first_annot {
            p.annotations(annots[first_annot..].iter().map(|(id, _, _)| *id));
        }
        if prepared
            .as_ref()
            .is_some_and(|s| s.page_has_marks(page_index))
        {
            // §14.7.4.4: key of the page's entry in the parent tree.
            p.struct_parents(page_index as i32);
        }
        let mut resources = p.resources();
        let mut fdict = resources.fonts();
        for f in &used_fonts {
            fdict.pair(Name(format!("F{f}").as_bytes()), uses[f].font_ref);
        }
        fdict.finish();
        if !res.shadings.is_empty() {
            let mut d = resources.shadings();
            for (n, r) in &res.shadings {
                d.pair(Name(n.as_bytes()), *r);
            }
        }
        if !patterns.is_empty() {
            let mut d = resources.patterns();
            for (n, p) in patterns.iter().enumerate() {
                d.pair(Name(format!("P{n}").as_bytes()), p.id);
            }
        }
        if !res.images.is_empty() {
            let mut d = resources.x_objects();
            for (n, r) in &res.images {
                d.pair(Name(n.as_bytes()), *r);
            }
        }
        if !res.alphas.is_empty() || !res.masks.is_empty() || res.multiply {
            let mut d = resources.ext_g_states();
            for (n, r) in &res.masks {
                d.pair(Name(n.as_bytes()), *r);
            }
            for a in &res.alphas {
                if let Some(r) = alpha_refs.get(a) {
                    d.pair(Name(alpha_name(*a).as_bytes()), *r);
                }
            }
            if let Some(r) = multiply_ref.filter(|_| res.multiply) {
                d.pair(Name(MULTIPLY), r);
            }
        }
        resources.finish();
        p.finish();
    }

    // Fonts.
    for face in &face_order {
        let u = &uses[face];
        let id = FaceId(*face);
        let info = fonts.info(id);
        let (data, index) = fonts.data(id);
        let subset = subsetter::subset(data, index, &u.remapper)
            .map_err(|e| PdfError::Subset(*face, format!("{e:?}")))?;
        let upem = f32::from(info.units_per_em);
        let to_pdf = |v: f32| v * 1000.0 / upem;
        let base = format!("{}+{}", subset_tag(*face), info.family.replace(' ', ""));
        let cid_id = alloc();
        let desc_id = alloc();
        let file_id = alloc();
        let cmap_id = alloc();

        pdf.type0_font(u.font_ref)
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid_id)
            .to_unicode(cmap_id);

        // Widths per CID, and the subset glyph each CID draws.
        let face_parsed = fonts.face(id);
        let mut widths = Vec::new();
        let mut cid_gids: Vec<u16> = Vec::with_capacity(u.cid_list.len());
        for (old, _) in &u.cid_list {
            let adv = face_parsed
                .as_ref()
                .and_then(|f| f.glyph_hor_advance(bo_text::ttf::GlyphId(*old)))
                .unwrap_or(0);
            widths.push(to_pdf(f32::from(adv)));
            cid_gids.push(u.remapper.get(*old).unwrap_or(0));
        }
        // ISO 32000-1 §9.7.4.2: Identity when every CID is its subset glyph id, otherwise a
        // stream of 2-byte glyph ids indexed by CID.
        let identity = cid_gids
            .iter()
            .enumerate()
            .all(|(i, g)| usize::from(*g) == i);
        let gid_map_id = (!identity).then(|| {
            let id = alloc();
            let bytes: Vec<u8> = cid_gids.iter().flat_map(|g| g.to_be_bytes()).collect();
            pdf.stream(id, &compress(&bytes))
                .filter(Filter::FlateDecode);
            id
        });
        let system_info = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        let mut cid = pdf.cid_font(cid_id);
        cid.subtype(CidFontType::Type2)
            .base_font(Name(base.as_bytes()))
            .system_info(system_info)
            .font_descriptor(desc_id)
            .default_width(0.0);
        if let Some(m) = gid_map_id {
            cid.cid_to_gid_map_stream(m);
        } else {
            cid.cid_to_gid_map_predefined(Name(b"Identity"));
        }
        cid.widths().consecutive(0, widths.iter().copied());
        cid.finish();

        let bbox = face_parsed
            .as_ref()
            .map_or(Rect::new(0.0, -200.0, 1000.0, 900.0), |f| {
                let b = f.global_bounding_box();
                Rect::new(
                    to_pdf(f32::from(b.x_min)),
                    to_pdf(f32::from(b.y_min)),
                    to_pdf(f32::from(b.x_max)),
                    to_pdf(f32::from(b.y_max)),
                )
            });
        let mut flags = FontFlags::NON_SYMBOLIC;
        if info.italic {
            flags |= FontFlags::ITALIC;
        }
        // ISO 19005-1 §6.3.5: a CIDFont subset lists the CIDs it holds in CIDSet
        // (CIDs are the consecutive new glyph ids 0..n here).
        let cid_set = flatten.then(|| {
            let id = alloc();
            let mut bits = vec![0_u8; widths.len().div_ceil(8)];
            for i in 0..widths.len() {
                bits[i / 8] |= 0x80 >> (i % 8);
            }
            pdf.stream(id, &bits);
            id
        });
        let mut fd = pdf.font_descriptor(desc_id);
        fd.name(Name(base.as_bytes()))
            .flags(flags)
            .bbox(bbox)
            .italic_angle(if info.italic { -12.0 } else { 0.0 })
            .ascent(to_pdf(f32::from(info.ascender)))
            .descent(to_pdf(f32::from(info.descender)))
            .cap_height(to_pdf(f32::from(info.ascender)) * 0.7)
            .stem_v(if info.bold { 140.0 } else { 80.0 })
            .font_file2(file_id);
        if let Some(cs) = cid_set {
            fd.cid_set(cs);
        }
        fd.finish();
        let compressed = compress(&subset);
        pdf.stream(file_id, &compressed)
            .filter(Filter::FlateDecode)
            .pair(Name(b"Length1"), subset.len() as i32);

        let mut cmap = UnicodeCmap::new(Name(b"Custom"), system_info);
        for (cid, (_, s)) in u.cid_list.iter().enumerate().skip(1) {
            // The marks after the first glyph of a cluster map to the empty string, so
            // extraction neither repeats the cluster nor shows the raw CID.
            cmap.pair_with_multiple(u16::try_from(cid).unwrap_or(u16::MAX), s.chars());
        }
        pdf.stream(cmap_id, &cmap.finish());
    }

    for (id, l, page_h) in &annots {
        let [x, y, w, rh] = l.rect;
        let mut a = pdf.annotation(*id);
        a.subtype(AnnotationType::Link);
        a.rect(Rect::new(x, page_h - y - rh, x + w, page_h - y));
        // No visible border: the page content already shows the link.
        a.border(0.0, 0.0, 0.0, None);
        // ISO 19005-1 §6.5.3 / 19005-2 §6.3.2: annotations are printed (F = Print).
        a.flags(AnnotationFlags::PRINT);
        match &l.target {
            LinkTarget::Uri(u) => {
                let uri = ascii_uri(u);
                a.action()
                    .action_type(ActionType::Uri)
                    .uri(Str(uri.as_bytes()));
            }
            LinkTarget::Page(p) => {
                if let Some(page) = page_ids.get(*p) {
                    a.action()
                        .action_type(ActionType::GoTo)
                        .destination()
                        .page(*page)
                        .fit();
                }
            }
        }
        a.finish();
    }

    pdf.pages(pages_id)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);

    if let Some(s) = &prepared {
        s.write(&mut pdf, &mut alloc, &page_ids, opts.lang.as_deref());
    }
    let outline = tags::write_outline(&mut pdf, &mut alloc, &opts.bookmarks, &page_ids, list);
    let doc_meta = xmp::DocMeta {
        title: meta.title.as_deref(),
        author: opts.author.as_deref(),
        creator: opts.creator.as_deref(),
        producer: PRODUCER,
        lang: opts.lang.as_deref(),
        date: opts.date,
        pdfa,
    };
    let metadata = pdfa.map(|_| {
        let id = alloc();
        let packet = xmp::packet(&doc_meta);
        // §14.3.2 metadata stream; ISO 19005-1 §6.7.2: not filtered.
        pdf.metadata(id, &packet);
        id
    });
    let profile = pdfa.map(|_| {
        let id = alloc();
        let icc = icc::srgb_profile();
        let data = compress(&icc);
        pdf.icc_profile(id, &data).n(3).filter(Filter::FlateDecode);
        id
    });
    let files = write_attachments(&mut pdf, &mut alloc, &opts.attachments, opts.date);

    let mut cat = pdf.catalog(catalog_id);
    cat.pages(pages_id);
    if let Some(o) = outline {
        // §12.3.3: the outline, shown when the file opens.
        cat.outlines(o);
        cat.page_mode(PageMode::UseOutlines);
    }
    if let Some(s) = &prepared {
        // §14.7.2 structure tree root; §14.7.1 MarkInfo: a tagged PDF.
        cat.pair(Name(b"StructTreeRoot"), s.root());
        cat.mark_info().marked(true);
    }
    if let Some(l) = &opts.lang {
        // §14.9.2.1 natural language of the document.
        cat.lang(TextStr(l));
    }
    if let Some(m) = metadata {
        cat.metadata(m);
    }
    if let Some(p) = profile {
        // ISO 19005-1 §6.2.2 / ISO 19005-2 §6.2.3: PDF/A output intent with an
        // embedded ICC profile (ISO 32000-1 §14.11.5).
        cat.output_intents()
            .push()
            .subtype(OutputIntentSubtype::PDFA)
            .output_condition_identifier(TextStr("sRGB IEC61966-2.1"))
            .output_condition(TextStr("sRGB"))
            .info(TextStr(SRGB_DESCRIPTION))
            .dest_output_profile(p);
    }
    if !files.is_empty() {
        // ISO 32000-1 §7.11.4 embedded files name tree; ISO 32000-2 §14.13 /AF.
        {
            let mut names = cat.names();
            let mut tree = names.embedded_files();
            let mut entries = tree.names();
            for (name, r) in &files {
                entries.insert(Str(name.as_bytes()), *r);
            }
        }
        cat.insert(Name(b"AF"))
            .array()
            .items(files.iter().map(|(_, r)| *r));
    }
    cat.finish();

    let mut info = pdf.document_info(info_id);
    info.producer(TextStr(PRODUCER));
    if let Some(t) = &meta.title {
        info.title(TextStr(t));
    }
    if let Some(a) = &opts.author {
        info.author(TextStr(a));
    }
    if let Some(c) = &opts.creator {
        info.creator(TextStr(c));
    }
    if let Some(d) = opts.date {
        info.creation_date(d.pdf());
        info.modified_date(d.pdf());
    }
    info.finish();
    // ISO 19005-1 §6.1.3: the trailer has a file identifier (ISO 32000-1 §14.4).
    if let Some(t) = &meta.title {
        id_hash.update(t.as_bytes());
    }
    let id = id_hash.digest();
    pdf.set_file_id((id.clone(), id));
    Ok(pdf.finish())
}

/// Write embedded file streams and file specifications (`/AFRelationship`
/// ISO 32000-2 §14.13.2, ISO 19005-3 §6.8); returns (name, file spec) pairs.
fn write_attachments(
    pdf: &mut Pdf,
    alloc: &mut dyn FnMut() -> Ref,
    files: &[Attachment],
    date: Option<PdfDate>,
) -> Vec<(String, Ref)> {
    let mut out = Vec::new();
    for f in files {
        let stream_id = alloc();
        let spec_id = alloc();
        let data = compress(&f.data);
        let mut ef = pdf.embedded_file(stream_id, &data);
        ef.filter(Filter::FlateDecode);
        ef.subtype(Name(f.mime.as_bytes()));
        let mut params = ef.params();
        params.size(f.data.len() as i32);
        if let Some(d) = date {
            params.modification_date(d.pdf());
        }
        params.finish();
        ef.finish();
        let mut spec = pdf.file_spec(spec_id);
        spec.path(Str(ascii_name(&f.name).as_bytes()));
        spec.unic_file(TextStr(&f.name));
        spec.description(TextStr(&f.description));
        spec.embedded_file_with_unicode(stream_id);
        spec.association_kind(if f.source {
            AssociationKind::Source
        } else {
            AssociationKind::Data
        });
        spec.finish();
        out.push((f.name.clone(), spec_id));
    }
    out
}

/// ASCII fallback of a file name for `/F` (the Unicode name goes in `/UF`).
fn ascii_name(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// File identifier from the content (ISO 32000-1 §14.4 suggests a digest of the
/// file; two 64-bit FNV-1a lanes give 16 bytes without a hash dependency).
struct IdHash([u64; 2]);

impl IdHash {
    fn new() -> Self {
        IdHash([0xcbf2_9ce4_8422_2325, 0x8422_2325_cbf2_9ce4])
    }

    fn update(&mut self, data: &[u8]) {
        for &b in data {
            for (i, h) in self.0.iter_mut().enumerate() {
                *h ^= u64::from(b) ^ (i as u64);
                *h = h.wrapping_mul(0x0100_0000_01b3);
            }
        }
    }

    fn digest(&self) -> Vec<u8> {
        let mut v = self.0[0].to_be_bytes().to_vec();
        v.extend(self.0[1].to_be_bytes());
        v
    }
}

// ---------------------------------------------------------------------------
// Vector graphics, transforms and images (ISO 32000-1 §8.4 graphics state,
// §8.5 path construction, §8.7.4.5 shadings, §8.9 images, §11.6.4.3 soft masks).
//
// The display list is y-down with origin top-left; PDF user space is y-up.
// Every command flips its own coordinates (`y → h − y`). A display-list
// transform M is therefore emitted as F·M·F (F = the flip), which composes
// correctly with the flipped coordinates of the commands inside it.
// ---------------------------------------------------------------------------

/// Name of the graphics state that multiplies.
const MULTIPLY: &[u8] = b"GMul";

/// Resources referenced by one page's content stream.
#[derive(Default)]
struct PageRes {
    alphas: Vec<u8>,
    /// Graphics states with the soft mask of a gradient.
    masks: Vec<(String, Ref)>,
    /// A group of the page multiplies.
    multiply: bool,
    shadings: Vec<(String, Ref)>,
    images: Vec<(String, Ref)>,
    /// PDF/A-1: transparency is flattened over a white page.
    flatten: bool,
    /// Opacity of each open push (1 for clips and transforms).
    groups: Vec<f32>,
}

impl PageRes {
    /// Product of the open opacity groups.
    fn group_alpha(&self) -> f32 {
        self.groups.iter().product()
    }

    /// When flattening, `color` (with its own alpha if `own`) composited over white.
    fn mix(&self, color: Rgba, own: bool) -> Rgba {
        if !self.flatten {
            return color;
        }
        let a = self.group_alpha() * if own { f32::from(color.3) / 255.0 } else { 1.0 };
        if a >= 0.999 {
            return Rgba(color.0, color.1, color.2, 255);
        }
        let m = |v: u8| {
            (f32::from(v) * a + 255.0 * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Rgba(m(color.0), m(color.1), m(color.2), 255)
    }
}

/// A shading to be written after the page content.
struct PendingShading {
    id: Ref,
    radial: bool,
    coords: [f32; 6],
    stops: Vec<GradientStop>,
    mask: Option<ShadingMask>,
}

/// The soft mask of a gradient whose colours let the page through differently.
struct ShadingMask {
    /// The graphics state that sets the mask.
    state: Ref,
    /// What the gradient covers.
    bounds: Rect,
}

/// A pattern to be written after the page content.
struct PendingPattern {
    id: Ref,
    /// Tile rows, pattern colour, fill colour.
    key: ([u8; 8], Rgba, Rgba),
}

/// Write a pattern tile as a coloured tiling pattern (ISO 32000-1 §8.7.3.2), anchored at the
/// top-left corner of a page `h` points high.
fn write_pattern(pdf: &mut Pdf, p: &PendingPattern, h: f32) {
    let (tile, fg, bg) = p.key;
    let mut c = Content::new();
    let clear = fg.3 < 255 || bg.3 < 255;
    // Pixels at the right and the lower side of an opaque tile reach into the next one, so that
    // lines through several tiles have no joints.
    let over = if clear { 0.0 } else { 0.05 };
    // A transparent pattern: each colour on its own pixels, with its own opacity (ISO 32000-1
    // §11.6.4.4 constant alpha).
    let mut layer = |tile: [u8; 8], color: Rgba| {
        if clear {
            c.set_parameters(Name(alpha_name(color.3).as_bytes()));
        }
        set_fill(&mut c, color);
        for (x, y, len) in bo_render::tile_runs(&tile) {
            let right = if x + len == 8 { over } else { 0.0 };
            let low = if y == 7 { over } else { 0.0 };
            let (x, y) = (f32::from(x), f32::from(7 - y));
            c.rect(x, y - low, f32::from(len) + right, 1.0 + low);
        }
        c.fill_nonzero();
    };
    if clear {
        layer(tile.map(|r| !r), bg);
    }
    layer(tile, fg);
    let content = c.finish();
    let px = bo_render::PAPER_PIXEL;
    let mut t = pdf.tiling_pattern(p.id, &content);
    t.paint_type(PaintType::Colored)
        .tiling_type(TilingType::ConstantSpacing)
        .bbox(Rect::new(0.0, -over, 8.0 + over, 8.0))
        .x_step(8.0)
        .y_step(8.0)
        .matrix([px, 0.0, 0.0, px, 0.0, h - 8.0 * px]);
    let mut r = t.resources();
    if clear {
        let mut states = r.ext_g_states();
        let mut alphas = vec![fg.3, bg.3];
        alphas.dedup();
        for a in alphas {
            states
                .insert(Name(alpha_name(a).as_bytes()))
                .start::<pdf_writer::writers::ExtGraphicsState<'_>>()
                .non_stroking_alpha(f32::from(a) / 255.0);
        }
    }
}

/// Image XObject ready to be written (decoded once per document).
enum ImageData {
    /// Baseline JPEG passed through with `DCTDecode`.
    Jpeg {
        data: Vec<u8>,
        width: u32,
        height: u32,
        components: u8,
    },
    /// Decoded samples (8 bit) plus an optional alpha channel for the soft mask.
    Raw {
        rgb: Vec<u8>,
        gray: bool,
        alpha: Option<Vec<u8>>,
        width: u32,
        height: u32,
    },
}

/// Conjugate a y-down transform by the page flip (see module note above).
fn flip_matrix(m: [f32; 6], h: f32) -> [f32; 6] {
    let [a, b, c, d, e, f] = m;
    [a, -b, -c, d, c * h + e, h - d * h - f]
}

fn alpha_name(a: u8) -> String {
    format!("A{a}")
}

/// Append path segments (flipped) to the content stream.
fn emit_path(c: &mut Content, segs: &[PathSeg], h: f32) {
    let mut cur = (0.0_f32, 0.0_f32);
    let mut start = cur;
    for s in segs {
        match *s {
            PathSeg::M(x, y) => {
                c.move_to(x, h - y);
                cur = (x, y);
                start = cur;
            }
            PathSeg::L(x, y) => {
                c.line_to(x, h - y);
                cur = (x, y);
            }
            // PDF has no quadratic segments: elevate to cubic.
            PathSeg::Q(qx, qy, x, y) => {
                let c1 = (
                    cur.0 + 2.0 / 3.0 * (qx - cur.0),
                    cur.1 + 2.0 / 3.0 * (qy - cur.1),
                );
                let c2 = (x + 2.0 / 3.0 * (qx - x), y + 2.0 / 3.0 * (qy - y));
                c.cubic_to(c1.0, h - c1.1, c2.0, h - c2.1, x, h - y);
                cur = (x, y);
            }
            PathSeg::C(x1, y1, x2, y2, x, y) => {
                c.cubic_to(x1, h - y1, x2, h - y2, x, h - y);
                cur = (x, y);
            }
            PathSeg::Z => {
                c.close_path();
                cur = start;
            }
        }
    }
}

fn set_stroke(c: &mut Content, s: &Stroke) {
    c.set_stroke_rgb(
        f32::from(s.color.0) / 255.0,
        f32::from(s.color.1) / 255.0,
        f32::from(s.color.2) / 255.0,
    );
    c.set_line_width(s.width);
    c.set_line_cap(match s.cap.as_str() {
        "round" => LineCapStyle::RoundCap,
        "square" => LineCapStyle::ProjectingSquareCap,
        _ => LineCapStyle::ButtCap,
    });
    c.set_line_join(match s.join.as_str() {
        "miter" => LineJoinStyle::MiterJoin,
        "bevel" => LineJoinStyle::BevelJoin,
        _ => LineJoinStyle::RoundJoin,
    });
    if s.dash.len() >= 2 {
        c.set_dash_pattern(s.dash.iter().copied(), 0.0);
    }
}

/// Use an alpha ExtGState inside the current `q … Q` when `a < 255` (never when
/// flattening for PDF/A-1: colours are mixed instead).
fn use_alpha(c: &mut Content, res: &mut PageRes, a: u8) {
    if a == 255 || res.flatten {
        return;
    }
    if !res.alphas.contains(&a) {
        res.alphas.push(a);
    }
    c.set_parameters(Name(alpha_name(a).as_bytes()));
}

#[allow(clippy::too_many_arguments)]
fn emit_vector_path(
    c: &mut Content,
    res: &mut PageRes,
    pending: &mut Vec<PendingShading>,
    alloc: &mut dyn FnMut() -> Ref,
    segs: &[PathSeg],
    fill: Option<&Paint>,
    stroke: Option<&Stroke>,
    h: f32,
) {
    match fill {
        Some(Paint::Solid { color }) => {
            c.save_state();
            use_alpha(c, res, color.3);
            set_fill(c, res.mix(*color, true));
            emit_path(c, segs, h);
            c.fill_nonzero();
            c.restore_state();
        }
        Some(Paint::Linear {
            x1,
            y1,
            x2,
            y2,
            stops,
        }) => {
            shade(
                c,
                res,
                pending,
                alloc,
                segs,
                h,
                false,
                [*x1, h - y1, *x2, h - y2, 0.0, 0.0],
                stops,
            );
        }
        Some(Paint::Radial { cx, cy, r, stops }) => {
            shade(
                c,
                res,
                pending,
                alloc,
                segs,
                h,
                true,
                [*cx, h - cy, 0.0, *cx, h - cy, *r],
                stops,
            );
        }
        None => {}
    }
    if let Some(s) = stroke {
        c.save_state();
        use_alpha(c, res, s.color.3);
        let color = res.mix(s.color, true);
        set_stroke(c, &Stroke { color, ..s.clone() });
        emit_path(c, segs, h);
        c.stroke();
        c.restore_state();
    }
}

#[allow(clippy::too_many_arguments)]
fn shade(
    c: &mut Content,
    res: &mut PageRes,
    pending: &mut Vec<PendingShading>,
    alloc: &mut dyn FnMut() -> Ref,
    segs: &[PathSeg],
    h: f32,
    radial: bool,
    coords: [f32; 6],
    stops: &[GradientStop],
) {
    if stops.is_empty() {
        return;
    }
    if stops.len() == 1 {
        emit_vector_path(
            c,
            res,
            pending,
            alloc,
            segs,
            Some(&Paint::Solid {
                color: stops[0].color,
            }),
            None,
            h,
        );
        return;
    }
    let id = alloc();
    let name = format!("Sh{}", res.shadings.len());
    res.shadings.push((name.clone(), id));
    c.save_state();
    let alpha = stops[0].color.3;
    let mut mask = None;
    if stops.iter().all(|s| s.color.3 == alpha) {
        use_alpha(c, res, alpha);
    } else if !res.flatten {
        // §11.6.5.2: how much of each colour is seen is a gradient of its own.
        let state = alloc();
        let name = format!("Gm{}", res.masks.len());
        c.set_parameters(Name(name.as_bytes()));
        res.masks.push((name, state));
        mask = Some(ShadingMask {
            state,
            bounds: bounds(segs, h),
        });
    }
    pending.push(PendingShading {
        id,
        radial,
        coords,
        stops: (stops.iter())
            .map(|s| GradientStop {
                color: res.mix(s.color, true),
                ..*s
            })
            .collect(),
        mask,
    });
    emit_path(c, segs, h);
    c.clip_nonzero();
    c.end_path();
    c.shading(Name(name.as_bytes()));
    c.restore_state();
}

/// The box around `segs` on a page `h` points high.
fn bounds(segs: &[PathSeg], h: f32) -> Rect {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |x: f32, y: f32| {
        b = [b[0].min(x), b[1].min(h - y), b[2].max(x), b[3].max(h - y)];
    };
    for s in segs {
        match s {
            PathSeg::M(x, y) | PathSeg::L(x, y) => add(*x, *y),
            PathSeg::C(x1, y1, x2, y2, x, y) => {
                add(*x1, *y1);
                add(*x2, *y2);
                add(*x, *y);
            }
            PathSeg::Q(x1, y1, x, y) => {
                add(*x1, *y1);
                add(*x, *y);
            }
            PathSeg::Z => {}
        }
    }
    Rect::new(b[0], b[1], b[2], b[3])
}

fn rgb(c: Rgba) -> [f32; 3] {
    [
        f32::from(c.0) / 255.0,
        f32::from(c.1) / 255.0,
        f32::from(c.2) / 255.0,
    ]
}

/// Write an axial/radial shading with an exponential (2 stops) or stitching
/// (n stops) function, ISO 32000-1 §7.10.3 / §7.10.4.
fn write_shading(pdf: &mut Pdf, alloc: &mut dyn FnMut() -> Ref, s: &PendingShading) {
    let mut stops = s.stops.clone();
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    if let Some(first) = stops.first().copied() {
        if first.offset > 0.0 {
            stops.insert(
                0,
                GradientStop {
                    offset: 0.0,
                    ..first
                },
            );
        }
    }
    if let Some(last) = stops.last().copied() {
        if last.offset < 1.0 {
            stops.push(GradientStop {
                offset: 1.0,
                ..last
            });
        }
    }
    let func = stop_function(pdf, alloc, &stops, &|c| rgb(c).to_vec());
    axial_or_radial(pdf, s.id, s, func, false);
    let Some(m) = &s.mask else { return };
    // §11.6.5.2 / §11.6.5.3: the mask is a group with the gradient in greys.
    let func = stop_function(pdf, alloc, &stops, &|c| vec![f32::from(c.3) / 255.0]);
    let (grey, form) = (alloc(), alloc());
    axial_or_radial(pdf, grey, s, func, true);
    let mut c = Content::new();
    c.shading(Name(b"G"));
    let content = c.finish();
    let mut x = pdf.form_xobject(form, &content);
    x.bbox(m.bounds);
    x.group().transparency().color_space().device_gray();
    x.resources().shadings().pair(Name(b"G"), grey);
    x.finish();
    let mut state = pdf.ext_graphics(m.state);
    state.soft_mask().subtype(MaskType::Luminosity).group(form);
}

/// The function from the way along a gradient to `value` of its colour.
fn stop_function(
    pdf: &mut Pdf,
    alloc: &mut dyn FnMut() -> Ref,
    stops: &[GradientStop],
    value: &dyn Fn(Rgba) -> Vec<f32>,
) -> Ref {
    let mut fns = Vec::new();
    for w in stops.windows(2) {
        let id = alloc();
        pdf.exponential_function(id)
            .domain([0.0, 1.0])
            .c0(value(w[0].color))
            .c1(value(w[1].color))
            .n(1.0);
        fns.push(id);
    }
    if fns.len() == 1 {
        fns[0]
    } else {
        let id = alloc();
        let bounds: Vec<f32> = stops[1..stops.len() - 1].iter().map(|s| s.offset).collect();
        pdf.stitching_function(id)
            .domain([0.0, 1.0])
            .functions(fns.iter().copied())
            .bounds(bounds)
            .encode(fns.iter().flat_map(|_| [0.0, 1.0]));
        id
    }
}

/// The shading `id` with the geometry of `s`, in colours or in greys.
fn axial_or_radial(pdf: &mut Pdf, id: Ref, s: &PendingShading, func: Ref, grey: bool) {
    let mut sh = pdf.function_shading(id);
    sh.shading_type(if s.radial {
        FunctionShadingType::Radial
    } else {
        FunctionShadingType::Axial
    });
    if grey {
        sh.color_space().device_gray();
    } else {
        sh.color_space().device_rgb();
    }
    sh.function(func);
    if s.radial {
        sh.coords(s.coords);
    } else {
        sh.coords(s.coords[..4].iter().copied());
    }
    sh.extend([true, true]);
}

/// Size and component count of a baseline/progressive JPEG (SOFn marker, ITU-T T.81 §B.2.2).
fn jpeg_info(data: &[u8]) -> Option<(u32, u32, u8)> {
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        let len = usize::from(u16::from_be_bytes([data[i + 2], data[i + 3]]));
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let h = u32::from(u16::from_be_bytes([data[i + 5], data[i + 6]]));
            let w = u32::from(u16::from_be_bytes([data[i + 7], data[i + 8]]));
            return Some((w, h, data[i + 9]));
        }
        i += 2 + len;
    }
    None
}

fn decode_png(data: &[u8]) -> Option<ImageData> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (n, gray, has_alpha) = match info.color_type {
        png::ColorType::Grayscale => (1, true, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::Rgba => (4, false, true),
        png::ColorType::Indexed => return None,
    };
    let color_n = if gray { 1 } else { 3 };
    let mut rgb = Vec::with_capacity(buf.len() / n * color_n);
    let mut alpha = has_alpha.then(|| Vec::with_capacity(buf.len() / n));
    for px in buf.chunks_exact(n) {
        rgb.extend_from_slice(&px[..color_n]);
        if let Some(a) = alpha.as_mut() {
            a.push(px[n - 1]);
        }
    }
    Some(ImageData::Raw {
        rgb,
        gray,
        alpha,
        width: info.width,
        height: info.height,
    })
}

/// Make a picture fit PDF/A: CMYK JPEGs become RGB samples (DeviceCMYK needs a
/// CMYK output intent, ISO 19005-1 §6.2.3.3 / ISO 19005-2 §6.2.4.3; ours is
/// sRGB) and, for PDF/A-1 (`flatten`), alpha and the opacity `group` are
/// composited over white (ISO 19005-1 §6.4: no soft masks).
fn conform_image(img: ImageData, bytes: &[u8], flatten: bool, group: u8) -> ImageData {
    let over_white = |v: u8, a: u32| ((u32::from(v) * a + 255 * (255 - a) + 127) / 255) as u8;
    let g = u32::from(group);
    match img {
        ImageData::Jpeg { components, .. } if components == 4 || (flatten && group < 255) => {
            let Some(d) = bo_raster::picfx::decode_rgba(bytes) else {
                return img;
            };
            let mut rgb = Vec::with_capacity(d.pixels.len() / 4 * 3);
            for px in d.pixels.chunks_exact(4) {
                let a = if flatten {
                    u32::from(px[3]) * g / 255
                } else {
                    255
                };
                rgb.extend(px[..3].iter().map(|&v| over_white(v, a)));
            }
            ImageData::Raw {
                rgb,
                gray: false,
                alpha: None,
                width: d.width,
                height: d.height,
            }
        }
        ImageData::Raw {
            rgb,
            gray,
            alpha,
            width,
            height,
        } if flatten && (alpha.is_some() || group < 255) => {
            let n = if gray { 1 } else { 3 };
            let out = rgb
                .chunks_exact(n)
                .enumerate()
                .flat_map(|(i, px)| {
                    let a = alpha
                        .as_ref()
                        .and_then(|al| al.get(i))
                        .map_or(255, |&v| u32::from(v))
                        * g
                        / 255;
                    px.iter()
                        .map(move |&v| over_white(v, a))
                        .collect::<Vec<u8>>()
                })
                .collect();
            ImageData::Raw {
                rgb: out,
                gray,
                alpha: None,
                width,
                height,
            }
        }
        other => other,
    }
}

fn load_image(data: &[u8]) -> Option<ImageData> {
    if data.starts_with(&[0xFF, 0xD8]) {
        let (width, height, components) = jpeg_info(data)?;
        return Some(ImageData::Jpeg {
            data: data.to_vec(),
            width,
            height,
            components,
        });
    }
    if data.starts_with(b"\x89PNG") {
        return decode_png(data);
    }
    None
}

fn write_image(pdf: &mut Pdf, alloc: &mut dyn FnMut() -> Ref, id: Ref, img: &ImageData) {
    match img {
        ImageData::Jpeg {
            data,
            width,
            height,
            components,
        } => {
            let mut x = pdf.image_xobject(id, data);
            x.filter(Filter::DctDecode);
            x.width(*width as i32).height(*height as i32);
            match components {
                1 => x.color_space().device_gray(),
                4 => x.color_space().device_cmyk(),
                _ => x.color_space().device_rgb(),
            }
            x.bits_per_component(8);
        }
        ImageData::Raw {
            rgb,
            gray,
            alpha,
            width,
            height,
        } => {
            let mask = alpha.as_ref().map(|a| {
                let mid = alloc();
                let data = compress(a);
                let mut m = pdf.image_xobject(mid, &data);
                m.filter(Filter::FlateDecode);
                m.width(*width as i32).height(*height as i32);
                m.color_space().device_gray();
                m.bits_per_component(8);
                mid
            });
            let data = compress(rgb);
            let mut x = pdf.image_xobject(id, &data);
            x.filter(Filter::FlateDecode);
            x.width(*width as i32).height(*height as i32);
            if *gray {
                x.color_space().device_gray();
            } else {
                x.color_space().device_rgb();
            }
            x.bits_per_component(8);
            if let Some(m) = mask {
                x.s_mask(m);
            }
        }
    }
}

/// Resolution of rasterised soft shadows / glows (pixels per point).
const BLUR_PX_PER_PT: f32 = 2.0;

/// A 1 × 1 image of `color` whose soft mask (ISO 32000-1, §11.6.5.3; it may have
/// other dimensions than its image, §11.6.5.2) is the blurred coverage `m`
/// scaled by the colour's alpha.
fn write_soft_image(
    pdf: &mut Pdf,
    alloc: &mut dyn FnMut() -> Ref,
    id: Ref,
    color: Rgba,
    m: &bo_raster::BlurMask,
) {
    let a = u32::from(color.3);
    let alpha: Vec<u8> = m
        .alpha
        .iter()
        .map(|&v| ((u32::from(v) * a + 127) / 255) as u8)
        .collect();
    let mid = alloc();
    let data = compress(&alpha);
    let mut s = pdf.image_xobject(mid, &data);
    s.filter(Filter::FlateDecode);
    s.width(m.width as i32).height(m.height as i32);
    s.color_space().device_gray();
    s.bits_per_component(8);
    s.finish();
    let rgb = [color.0, color.1, color.2];
    let mut x = pdf.image_xobject(id, &rgb);
    x.width(1).height(1);
    x.color_space().device_rgb();
    x.bits_per_component(8);
    x.s_mask(mid);
}

/// Draw an image XObject into the destination rect (crop = l,t,r,b fractions).
fn emit_image(
    c: &mut Content,
    name: &str,
    [x, y, w, hh]: [f32; 4],
    crop: Option<[f32; 4]>,
    rotation: f32,
    h: f32,
) {
    let [cl, ct, cr, cb] = crop.unwrap_or([0.0; 4]);
    let fw = w / (1.0 - cl - cr).max(1e-3);
    let fh = hh / (1.0 - ct - cb).max(1e-3);
    let x0 = x - cl * fw;
    let y0 = y - ct * fh;
    c.save_state();
    if rotation != 0.0 {
        let (s, co) = rotation.to_radians().sin_cos();
        let (cx, cy) = (x + w / 2.0, y + hh / 2.0);
        // Rotation about the centre in y-down space, conjugated by the flip.
        let m = [co, s, -s, co, cx - co * cx + s * cy, cy - s * cx - co * cy];
        c.transform(flip_matrix(m, h));
    }
    c.rect(x, h - y - hh, w, hh);
    c.clip_nonzero();
    c.end_path();
    c.transform([fw, 0.0, 0.0, fh, x0, h - y0 - fh]);
    c.x_object(Name(name.as_bytes()));
    c.restore_state();
}

fn set_fill(c: &mut Content, color: Rgba) {
    c.set_fill_rgb(
        f32::from(color.0) / 255.0,
        f32::from(color.1) / 255.0,
        f32::from(color.2) / 255.0,
    );
}

/// Six-letter subset tag (ISO 32000-1 §9.6.4).
fn subset_tag(face: u32) -> String {
    let mut n = face.wrapping_mul(2_654_435_761);
    (0..6)
        .map(|_| {
            let c = (b'A' + (n % 26) as u8) as char;
            n /= 26;
            c
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_render::PageList;

    #[test]
    fn empty_document_is_valid_pdf() {
        let list = DisplayList {
            pages: vec![PageList {
                width: 595.0,
                height: 842.0,
                commands: vec![],
            }],
        };
        let bytes = write_pdf(&list, &FontManager::new(), &PdfMeta::default()).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("/MediaBox [0 0 595 842]"));
        assert!(s.trim_end().ends_with("%%EOF"));
    }

    // source: ISO 32000-1 §12.5.6.5 (link annotations), §12.6.4.7 (URI actions),
    // §12.6.4.2 (go-to actions), §12.3.2.2 (explicit destinations).
    #[test]
    fn link_annotations_for_urls_and_pages() {
        let page = || PageList {
            width: 720.0,
            height: 540.0,
            commands: vec![],
        };
        let list = DisplayList {
            pages: vec![page(), page(), page()],
        };
        let link = |page, rect, target| PdfLink { page, rect, target };
        let opts = PdfOptions {
            links: vec![
                link(
                    0,
                    [60.0, 330.0, 100.0, 20.0],
                    LinkTarget::Uri("https://example.vn/tài liệu".into()),
                ),
                link(0, [200.0, 400.0, 50.0, 50.0], LinkTarget::Page(2)),
                // Left out: no such target page, no such page, empty box.
                link(1, [0.0, 0.0, 10.0, 10.0], LinkTarget::Page(7)),
                link(9, [0.0, 0.0, 10.0, 10.0], LinkTarget::Page(0)),
                link(1, [0.0, 0.0, 0.0, 10.0], LinkTarget::Page(0)),
            ],
            ..PdfOptions::default()
        };
        let bytes = write_pdf_with_options(
            &list,
            &FontManager::new(),
            &PdfMeta::default(),
            &BTreeMap::<String, Vec<u8>>::new(),
            &opts,
        )
        .unwrap();
        let s = String::from_utf8_lossy(&bytes);
        assert_eq!(s.matches("/Subtype /Link").count(), 2, "{s}");
        // Page space has its origin at the bottom: y = 540 − 330 − 20 … 540 − 330.
        assert!(s.contains("/Rect [60 190 160 210]"), "{s}");
        assert!(s.contains("/Rect [200 90 250 140]"), "{s}");
        assert!(s.contains("/S /URI"), "{s}");
        assert!(
            s.contains("/URI (https://example.vn/t%C3%A0i%20li%E1%BB%87u)"),
            "{s}"
        );
        assert!(s.contains("/S /GoTo"), "{s}");
        assert!(s.contains("/Fit]"), "{s}");
        assert!(s.contains("/F 4"), "{s}");
        // Only the first page lists annotations.
        assert_eq!(s.matches("/Annots [").count(), 1, "{s}");
        // No links: no annotations at all.
        let plain = write_pdf(&list, &FontManager::new(), &PdfMeta::default()).unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("/Annots"));
    }

    #[test]
    fn subset_tags_are_uppercase() {
        let t = subset_tag(3);
        assert_eq!(t.len(), 6);
        assert!(t.chars().all(|c| c.is_ascii_uppercase()));
    }
    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
                .unwrap();
        }
        out
    }

    #[test]
    fn slide_patterns_are_tiled_and_shading_keeps_its_mix() {
        let fill = |paper| Command::FillPattern {
            x: 10.0,
            y: 10.0,
            w: 50.0,
            h: 20.0,
            tile: [0xF0, 0, 0, 0, 0, 0, 0, 0x81],
            fg: Rgba(255, 0, 0, 255),
            bg: Rgba(255, 255, 255, 255),
            paper,
        };
        let pdf = |commands| {
            let page = PageList {
                width: 200.0,
                height: 100.0,
                commands,
            };
            let list = DisplayList { pages: vec![page] };
            let images: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let fonts = FontManager::new();
            let b = write_pdf_with_images(&list, &fonts, &PdfMeta::default(), &images).unwrap();
            String::from_utf8_lossy(&b).into_owned()
        };
        // Transparent colours: both opacities are in the pattern's own resources.
        let mut soft = fill(true);
        if let Command::FillPattern { fg, bg, .. } = &mut soft {
            (fg.3, bg.3) = (128, 0);
        }
        let s = pdf(vec![soft]);
        assert_eq!(s.matches("/PatternType 1").count(), 1);
        assert!(s.contains("/ca 0.5019") && s.contains("/ca 0"), "{s}");
        // The same pattern twice is written once.
        let s = pdf(vec![fill(true), fill(true)]);
        assert_eq!(s.matches("/PatternType 1").count(), 1);
        assert!(s.contains("/P0 "), "{s}");
        assert!(!pdf(vec![fill(false)]).contains("/PatternType"));
        // The tiles overlap, those of transparent colours do not.
        assert!(s.contains("/BBox [0 -0.05 8.05 8]"), "{s}");
        assert_eq!(
            bo_render::tile_runs(&[0xF0, 0, 0, 0, 0, 0, 0, 0x81]),
            [(0, 0, 4), (0, 7, 1), (7, 7, 1)]
        );
    }

    #[test]
    fn vector_commands_and_images() {
        let tri = vec![
            PathSeg::M(0.0, 0.0),
            PathSeg::Q(50.0, 0.0, 50.0, 50.0),
            PathSeg::L(0.0, 50.0),
            PathSeg::Z,
        ];
        let stop = |offset, c| GradientStop {
            offset,
            color: Rgba(c, c, c, 255),
        };
        let list = DisplayList {
            pages: vec![PageList {
                width: 200.0,
                height: 100.0,
                commands: vec![
                    Command::PushTransform {
                        m: [1.0, 0.0, 0.0, 1.0, 10.0, 10.0],
                    },
                    Command::Path {
                        segs: tri.clone(),
                        fill: Some(Paint::Linear {
                            x1: 0.0,
                            y1: 0.0,
                            x2: 50.0,
                            y2: 0.0,
                            stops: vec![stop(0.0, 0), stop(0.5, 128), stop(1.0, 255)],
                        }),
                        stroke: Some(Stroke {
                            width: 1.0,
                            color: Rgba(0, 0, 0, 128),
                            dash: vec![3.0, 1.0],
                            cap: "round".into(),
                            join: "miter".into(),
                        }),
                    },
                    Command::PopTransform,
                    Command::PushClipPath { segs: tri },
                    Command::Image {
                        x: 0.0,
                        y: 0.0,
                        w: 40.0,
                        h: 20.0,
                        image: "a.png".into(),
                        crop: Some([0.1, 0.0, 0.0, 0.0]),
                        rotation: 0.0,
                    },
                    Command::PopClip,
                ],
            }],
        };
        let mut images = BTreeMap::new();
        images.insert("a.png".to_owned(), tiny_png());
        let bytes = write_pdf_with_images(&list, &FontManager::new(), &PdfMeta::default(), &images)
            .unwrap();
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("/ShadingType 2"));
        assert!(s.contains("/FunctionType 3"));
        assert!(s.contains("/Subtype /Image"));
        assert!(s.contains("/SMask"));
        assert!(s.contains("/ca 0.5"));
        assert!(s.trim_end().ends_with("%%EOF"));
    }

    /// A gradient that fades out: the page shows through as much as its colours say.
    #[test]
    fn a_fading_gradient_has_a_soft_mask() {
        let pdf = |alphas: [u8; 2]| {
            let [a, z] = [(0.0, alphas[0]), (1.0, alphas[1])].map(|(offset, a)| GradientStop {
                offset,
                color: Rgba(0, 0, 0, a),
            });
            let segs = vec![
                PathSeg::M(10.0, 10.0),
                PathSeg::L(60.0, 10.0),
                PathSeg::L(60.0, 30.0),
                PathSeg::Z,
            ];
            let list = DisplayList {
                pages: vec![PageList {
                    width: 200.0,
                    height: 100.0,
                    commands: vec![Command::Path {
                        segs,
                        fill: Some(Paint::Linear {
                            x1: 10.0,
                            y1: 0.0,
                            x2: 60.0,
                            y2: 0.0,
                            stops: vec![a, z],
                        }),
                        stroke: None,
                    }],
                }],
            };
            let bytes = write_pdf_with_images(
                &list,
                &FontManager::new(),
                &PdfMeta::default(),
                &BTreeMap::<String, Vec<u8>>::new(),
            )
            .unwrap();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        let fading = pdf([0, 255]);
        assert!(fading.contains("/S /Luminosity"));
        assert!(fading.contains("/BBox [10 70 60 90]"));
        assert!(fading.contains("/DeviceGray"));
        let even = pdf([128, 128]);
        assert!(!even.contains("/S /Luminosity") && even.contains("/ca 0.5"));
        assert!(!pdf([255, 255]).contains("/ExtGState"));
    }

    #[test]
    fn flip_matrix_conjugates() {
        // Translation by (10, 20) in y-down space is (10, −20) in PDF space.
        assert_eq!(
            flip_matrix([1.0, 0.0, 0.0, 1.0, 10.0, 20.0], 100.0),
            [1.0, 0.0, 0.0, 1.0, 10.0, -20.0]
        );
        assert_eq!(
            jpeg_info(&[0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 4, 0, 3, 3]),
            Some((3, 4, 3))
        );
    }
}
