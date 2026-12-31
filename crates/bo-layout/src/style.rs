//! Effective properties (ECMA-376 Part 1, §17.7.2 Style hierarchy):
//! document defaults → paragraph style chain → numbering level → direct formatting;
//! runs additionally get the character style chain.

use bo_model::{
    Color, Document, NumRef, ParaProps, Paragraph, RunProps, StyleKind, Underline, VertAlign,
};
use bo_text::{FaceId, FontManager};

/// Word-processor defaults when neither direct formatting nor styles specify a value
/// (ECMA-376 Part 1, §17.7.5.5: 10 pt; application default face).
pub const DEFAULT_FONT: &str = "Times New Roman";
pub const DEFAULT_SIZE_PT: f32 = 10.0;

/// Font slot of a character (ECMA-376 Part 1, §17.3.2.26 rFonts): which of the four
/// fonts of a run displays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Ascii = 0,
    HAnsi = 1,
    EastAsia = 2,
    Cs = 3,
}

/// Slot of `c` in a run (§17.3.2.26, by Unicode block): complex script runs
/// (§17.3.2.7 cs, §17.3.2.30 rtl) and complex script blocks use the cs font, East Asian
/// blocks the eastAsia font, U+0000–U+007F the ascii font, everything else hAnsi —
/// except that `w:hint="eastAsia"` sends the characters shared between Latin and East
/// Asian use (Latin-1 symbols, general punctuation, letterlike symbols…) to eastAsia.
pub fn slot_of(c: char, hint_east_asia: bool, complex_run: bool) -> Slot {
    let u = c as u32;
    if complex_run {
        return Slot::Cs;
    }
    match u {
        0x0590..=0x08FF
        | 0x0900..=0x0DFF
        | 0x0E00..=0x0EFF
        | 0x1780..=0x17FF
        | 0xFB1D..=0xFDFF
        | 0xFE70..=0xFEFF => Slot::Cs,
        0x1100..=0x11FF
        | 0x2E80..=0x2FFF
        | 0x3000..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7AF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFFEF
        | 0x20000..=0x2FFFF => Slot::EastAsia,
        0..=0x7F => Slot::Ascii,
        0x00A1..=0x00FF | 0x2000..=0x2BFF if hint_east_asia => Slot::EastAsia,
        _ => Slot::HAnsi,
    }
}

/// Font family names of the four slots of effective run properties (§17.3.2.26),
/// theme fonts (§17.18.96) resolved with the document's font scheme.
pub fn slot_families(doc: &Document, rp: &RunProps) -> [String; 4] {
    let th = |t: &Option<String>| t.as_deref().and_then(|t| doc.theme_fonts.resolve(t));
    let ascii = th(&rp.theme_ascii)
        .or(rp.font.as_deref())
        .unwrap_or(DEFAULT_FONT)
        .to_owned();
    let h_ansi = if rp.font_h_ansi.is_none() && rp.theme_h_ansi.is_none() {
        ascii.clone()
    } else {
        th(&rp.theme_h_ansi)
            .or(rp.font_h_ansi.as_deref())
            .map_or_else(|| ascii.clone(), str::to_owned)
    };
    let east = th(&rp.theme_east_asia)
        .or(rp.font_east_asia.as_deref())
        .map_or_else(|| h_ansi.clone(), str::to_owned);
    let cs = th(&rp.theme_cs)
        .or(rp.font_cs.as_deref())
        .map_or_else(|| h_ansi.clone(), str::to_owned);
    [ascii, h_ansi, east, cs]
}

/// Fully resolved run formatting used by layout.
#[derive(Debug, Clone, PartialEq)]
pub struct RunStyle {
    /// Face of the ascii slot (metrics of empty lines, labels, …).
    pub face: FaceId,
    /// Faces of the four font slots (see [`Slot`]).
    pub faces: [FaceId; 4],
    /// `w:hint="eastAsia"` (§17.18.42).
    pub hint_east_asia: bool,
    /// Complex script run (§17.3.2.7 cs / §17.3.2.30 rtl).
    pub complex: bool,
    /// §17.3.2.16 i: a face without an italic design is slanted ([`Self::slants`]).
    pub italic: bool,
    /// Pair kerning applies (§17.3.2.19 kern: font size ≥ the threshold).
    pub kern: bool,
    /// Effective glyph size (after super/subscript scaling).
    pub size: f32,
    /// Baseline shift (points, positive = down).
    pub shift: f32,
    pub color: Color,
    pub underline: Underline,
    pub strike: bool,
    pub double_strike: bool,
    pub highlight: Option<Color>,
    /// Screen pattern of the character shading drawn over `highlight` (§17.18.78).
    pub shade: Option<crate::ShadePattern>,
    pub caps: bool,
    /// Extra advance after each character (points).
    pub spacing: f32,
    pub hidden: bool,
    pub link: Option<String>,
    /// Tracked insertion/deletion shown in markup: (author colour, deleted).
    pub revision: Option<(Color, bool)>,
    /// OpenType features for the shaper ([MS-DOCX] w14 typography).
    pub features: std::sync::Arc<[([u8; 4], u32)]>,
    /// Horizontal glyph scale (§17.3.2.43 w; 1 = 100 %).
    pub scale_x: f32,
    /// Factor for the advances of `face` where it stands in for a font of another width
    /// ([`FontManager::stand_in_width`]).
    pub stand_in: f32,
    /// Border around the run (§17.3.2.4 bdr).
    pub border: Option<bo_model::Border>,
    /// Two lines in one (§17.3.2.10 eastAsianLayout `w:combine`).
    pub combine: bool,
    /// Brackets around combined text (§17.18.8 `ST_CombineBrackets`).
    pub combine_brackets: Option<(char, char)>,
    /// Glyph effects for the renderer.
    pub fx: Option<std::sync::Arc<crate::charfx::TextFx>>,
    /// Text line extents of the run's font in em: ascent, descent, external leading
    /// ([`bo_text::FontManager::line_extent`]).
    pub line: (f32, f32, f32),
    /// Line extents of the East Asian slot's font (§17.3.2.26 rFonts eastAsia): text drawn
    /// with it takes that font's line height (r13-26, docs/ui/REPORT.md "Dàn trang vòng 13").
    pub line_ea: (f32, f32, f32),
    /// A list label (§17.9.6 lvlText): as measured in the reference word processor, its
    /// font can raise the line top but its descent does not lower the line bottom.
    pub label: bool,
    /// Super/subscript (§17.3.2.42 vertAlign): (base size, its baseline shift). Its line
    /// extents are those of the base size, unshifted — the reference word processor does
    /// not make the line taller for it (measured black-box, docs/ui/REPORT.md "Dàn trang
    /// vòng 3", cal-30).
    pub script: Option<(f32, f32)>,
    /// Small caps (§17.3.2.33): the size of its lower-case letters.
    pub small: Option<f32>,
    /// The style of those letters ([`small_caps_style`]).
    pub is_small: bool,
}

/// Effective paragraph properties of `p`.
pub fn para_props(doc: &Document, p: &Paragraph) -> ParaProps {
    let style_id = p.props.style.clone().or_else(|| {
        doc.styles
            .default_of(StyleKind::Paragraph)
            .map(|s| s.id.clone())
    });
    let mut eff = doc.default_para.clone();
    if let Some(id) = &style_id {
        let (sp, _) = doc.styles.resolve_paragraph(id);
        eff = sp.inherit(&eff);
    }
    // A style's numPr takes the level linked to the style (§17.9.23 pStyle).
    let num = p.props.num.or_else(|| {
        let n = eff.num?;
        Some(match &style_id {
            Some(id) => doc.numbering.level_for_style(n, id),
            None => n,
        })
    });
    if let Some(n) = num.filter(|n| n.num_id != 0) {
        if let Some(level) = doc.numbering.level(n) {
            eff = level.ppr.inherit(&eff);
        }
    }
    let mut out = p.props.inherit(&eff);
    out.style = style_id;
    out.num = num.filter(|n| n.num_id != 0);
    out
}

/// Run properties contributed by the paragraph's style chain.
pub fn para_style_run(doc: &Document, para: &ParaProps) -> RunProps {
    let mut r = doc.default_run.clone();
    if let Some(id) = &para.style {
        let (_, sr) = doc.styles.resolve_paragraph(id);
        r = sr.inherit(&r);
    }
    r
}

/// Effective run properties for a run inside a paragraph whose style run props are `base`.
pub fn run_props(doc: &Document, base: &RunProps, direct: &RunProps) -> RunProps {
    let mut r = base.clone();
    if let Some(id) = &direct.style {
        r = doc.styles.resolve_character(id).inherit(&r);
    }
    direct.inherit(&r)
}

/// How far a superscript is raised and a subscript lowered, in em: 0.34 and 0.085, but no more
/// than the font says for the first, and nothing where it says so for the second (OpenType `OS/2.ySuperscriptYOffset`, `ySubscriptYOffset`; measured, layout
/// round 20, 25 fonts: Cambria, Georgia, Century, Palatino Linotype… 0.25–0.28 em, the others
/// 0.32–0.41).
fn script_offsets(info: &bo_text::FaceInfo) -> (f32, f32) {
    let (up, down) = info.script_offsets;
    if up == 0 || i16::try_from(up).is_err() {
        return (0.34, 0.085);
    }
    let em = f32::from(info.units_per_em.max(1));
    let down = if down == 0 { 0.0 } else { 0.085 };
    ((f32::from(up) / em).min(0.34), down)
}

/// Size of a superscript / subscript run of base size `size` (points): 0.65 × the size
/// rounded to the nearest half point, at least half a point.
fn script_size(size: f32) -> f32 {
    ((size * 0.65 * 2.0).round() / 2.0).max(0.5)
}

/// Size of the lower-case letters of a small caps run (§17.3.2.33 smallCaps): 0.8 × the size
/// rounded to the nearest half point (measured, layout round 17: every size from 6 to 22 pt,
/// 24–36 pt, and with superscript or subscript: 6 → 5, 11 → 9, 12 → 9.5, 36 → 29 pt).
fn small_caps_size(size: f32) -> f32 {
    ((size * 0.8 * 2.0).round() / 2.0).max(0.5)
}

impl RunStyle {
    /// Italic text drawn with `face`, which has no italic design.
    pub fn slants(&self, fonts: &FontManager, face: FaceId) -> bool {
        self.italic && !fonts.info(face).italic
    }
}

/// Turn effective run properties into a layout style.
pub fn run_style(doc: &Document, fonts: &mut FontManager, rp: &RunProps) -> Option<RunStyle> {
    let (bold, italic) = (rp.bold.unwrap_or(false), rp.italic.unwrap_or(false));
    let fam = slot_families(doc, rp);
    let face = fonts.resolve(&fam[0], bold, italic)?;
    let mut faces = [face; 4];
    for i in 1..4 {
        if fam[i] != fam[0] {
            faces[i] = fonts.resolve(&fam[i], bold, italic).unwrap_or(face);
        }
    }
    // §17.3.2.19 kern: kerning from this size (half-points) up; absent = no kerning.
    let kern = match (rp.kern, rp.size) {
        (Some(k), Some(sz)) => k.0 > 0 && sz.0 >= k.0,
        (Some(k), None) => k.0 > 0 && DEFAULT_SIZE_PT * 2.0 >= k.0 as f32,
        _ => false,
    };
    let mut size = rp.size.map_or(DEFAULT_SIZE_PT, bo_model::HalfPoints::to_pt);
    let mut shift = 0.0;
    let mut script = None;
    match rp.vert_align {
        // §17.3.2.42 vertAlign: the reference word processor draws super/subscripts at
        // 0.65 × the size rounded to the nearest half point (8 → 5, 11 → 7, 12 → 8,
        // 13 → 8.5, 14 → 9 pt), a superscript raised 0.34 em and a subscript lowered
        // 0.085 em of the base size (measured black-box, docs/ui/REPORT.md "Dàn trang
        // vòng 3", cal-30: Times New Roman / Calibri / Arial 8–24 pt).
        Some(VertAlign::Superscript) => {
            shift = -size * script_offsets(fonts.info(face)).0;
            script = Some((size, shift));
            size = script_size(size);
        }
        Some(VertAlign::Subscript) => {
            shift = size * script_offsets(fonts.info(face)).1;
            script = Some((size, shift));
            size = script_size(size);
        }
        _ => {}
    }
    // §17.3.2.24 position: raised (positive) or lowered text, in half-points.
    if let Some(pos) = rp.position {
        shift -= pos as f32 / 2.0;
    }
    // §17.3.2.33 smallCaps, without effect beside §17.3.2.5 caps.
    let small_caps = rp.small_caps.unwrap_or(false);
    let small = (small_caps && !rp.caps.unwrap_or(false)).then(|| small_caps_size(size));
    Some(RunStyle {
        face,
        faces,
        hint_east_asia: rp.font_hint.as_deref() == Some("eastAsia"),
        complex: rp.complex.unwrap_or(false) || rp.rtl.unwrap_or(false),
        italic,
        kern,
        size,
        shift,
        // §17.3.2.6: a theme colour follows the document theme.
        color: doc.run_color(rp).unwrap_or(Color::BLACK),
        underline: rp.underline.unwrap_or(Underline::None),
        strike: rp.strike.unwrap_or(false),
        double_strike: rp.double_strike.unwrap_or(false),
        highlight: rp.highlight.or_else(|| crate::charfx::shading_color(rp)),
        shade: crate::charfx::run_shade_pattern(rp),
        caps: rp.caps.unwrap_or(false) || small_caps,
        spacing: rp.spacing.map_or(0.0, bo_model::Twips::to_pt),
        hidden: rp.hidden.unwrap_or(false),
        link: rp.link.clone(),
        revision: None,
        features: crate::charfx::features_of(rp).into(),
        scale_x: rp.scale.map_or(1.0, |w| w.clamp(1, 600) as f32 / 100.0),
        stand_in: fonts.stand_in_width(&fam[0], face, bold),
        border: rp.border.clone().filter(bo_model::Border::is_visible),
        combine: rp
            .east_asian
            .as_ref()
            .is_some_and(|e| e.combine == Some(true)),
        combine_brackets: rp
            .east_asian
            .as_ref()
            .and_then(bo_model::run_fx::EastAsianLayout::brackets),
        fx: crate::charfx::TextFx::of(rp).map(std::sync::Arc::new),
        line: fonts.line_extent(&fam[0], face),
        line_ea: if faces[2] == face {
            fonts.line_extent(&fam[0], face)
        } else {
            fonts.line_extent(&fam[2], faces[2])
        },
        label: false,
        script,
        small,
        is_small: false,
    })
}

/// The style of the lower-case letters of a small caps run ([`RunStyle::small`]): the line
/// keeps the height of the run's own size (measured, layout round 17: 13.4 pt lines of
/// 11 pt Calibri with or without the property).
pub fn small_caps_style(st: &RunStyle) -> Option<RunStyle> {
    let size = st.small?;
    Some(RunStyle {
        size,
        script: st.script.or(Some((st.size, 0.0))),
        small: None,
        is_small: true,
        ..st.clone()
    })
}

/// Colour of `auto` text (§17.3.2.6 color `w:val="auto"`) on the shading `bg`: white
/// when the shading is dark. Measured on the reference word processor's PDF export (run,
/// paragraph and cell shading alike, 70 fills): white exactly when the Rec. 601 luma
/// 0.299 R + 0.587 G + 0.114 B rounds below 60 (#3B3B3B, #900090 = 59.5 white; #3C3C3C,
/// #C80000 = 59.8, #8000C0 black). Layout round 12.
#[must_use]
pub fn auto_text_on(bg: Color) -> Color {
    let luma = 0.299 * f32::from(bg.r) + 0.587 * f32::from(bg.g) + 0.114 * f32::from(bg.b);
    if luma.round() < 60.0 {
        Color::WHITE
    } else {
        Color::BLACK
    }
}

/// Colours used to tell revision authors apart (BlueDoc palette).
const AUTHOR_COLORS: [Color; 8] = [
    // The first reviewer: the red desktop word processors give the first author "by
    // author" (measured #D13438 on the reference, BlueDoc round 6).
    Color {
        r: 0xD1,
        g: 0x34,
        b: 0x38,
    },
    Color {
        r: 0x1F,
        g: 0x5F,
        b: 0xA8,
    },
    Color {
        r: 0x2E,
        g: 0x7D,
        b: 0x32,
    },
    Color {
        r: 0x7B,
        g: 0x3F,
        b: 0xA0,
    },
    Color {
        r: 0xC0,
        g: 0x5A,
        b: 0x00,
    },
    Color {
        r: 0x00,
        g: 0x83,
        b: 0x8F,
    },
    Color {
        r: 0x8D,
        g: 0x6E,
        b: 0x00,
    },
    Color {
        r: 0xAD,
        g: 0x14,
        b: 0x57,
    },
];

/// Colour of tracked moves (§17.13.5.22 moveFrom, §17.13.5.25 moveTo), the same for
/// every author so that both halves of a move read as one change (BlueOffice's own
/// choice; the specification leaves the display to applications).
pub const MOVE_COLOR: Color = Color {
    r: 0x1B,
    g: 0x7A,
    b: 0x3E,
};

thread_local! {
    /// Reviewers in the order they were first seen (layout runs in document order), so the
    /// first author gets the first colour, the next one the second, as word processors
    /// colour changes "by author".
    static AUTHORS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Colour of a revision author: by order of appearance, stable for the process.
pub fn author_color(author: &str) -> Color {
    let h = bo_model::fingerprint(author);
    let i = AUTHORS.with(|a| {
        let mut a = a.borrow_mut();
        if let Some(i) = a.iter().position(|k| *k == h) {
            i
        } else {
            a.push(h);
            a.len() - 1
        }
    });
    AUTHOR_COLORS[i % AUTHOR_COLORS.len()]
}

/// Apply the tracked-change display (ECMA-376 Part 1, §17.13.5) to a run style.
/// In the markup view, `marks` can leave the changes of hidden reviewers (or every
/// insertion/deletion) unmarked, shown as if accepted, and can move deleted text out
/// of the line into the markup area's balloons.
pub fn revision_style(
    mut st: RunStyle,
    rp: &RunProps,
    view: crate::RevisionView,
    marks: &crate::MarkFilter,
) -> RunStyle {
    use crate::RevisionView as V;
    // §17.3.2.41 vanish: shown with the formatting marks, dotted underline.
    if marks.show_hidden && rp.hidden == Some(true) {
        st.hidden = false;
        if st.underline == Underline::None {
            st.underline = Underline::Dotted;
        }
    }
    match view {
        V::Markup => {
            let plain = |author: &str| marks.hide_ins_del || marks.hides(author);
            // A deletion wins over the insertion it removes (inserted, then deleted).
            if let Some(d) = &rp.del {
                let moved = d.moved && !marks.no_moves;
                if plain(&d.info.author) || marks.deletions_in_balloons {
                    st.hidden = true;
                } else if moved {
                    // Moved away: double strikethrough in the move colour (Advanced Track
                    // Changes Options › Moves).
                    let color = marks.move_from_color.unwrap_or(MOVE_COLOR);
                    st.color = color;
                    st.revision = Some((color, true));
                    apply_del_mark(&mut st, marks.move_from_mark.unwrap_or(2));
                } else {
                    st.color = marks
                        .del_color
                        .unwrap_or_else(|| author_color(&d.info.author));
                    st.revision = Some((st.color, true));
                    // Advanced Track Changes Options › Deletions.
                    apply_del_mark(&mut st, marks.del_mark);
                }
            } else if let Some(i) = rp.ins.as_ref().filter(|i| !plain(&i.info.author)) {
                let moved = i.moved && !marks.no_moves;
                let own = st.color;
                let color = if moved {
                    marks.move_to_color.unwrap_or(MOVE_COLOR)
                } else {
                    marks
                        .ins_color
                        .unwrap_or_else(|| author_color(&i.info.author))
                };
                st.revision = Some((color, false));
                st.color = color;
                // Advanced Track Changes Options › Insertions / Moves (moved here: double
                // underline by default).
                let code = if moved {
                    marks.move_to_mark.unwrap_or(3)
                } else {
                    marks.ins_mark
                };
                apply_ins_mark(&mut st, code, own);
            } else if let Some(c) = rp.change.as_ref().filter(|_| marks.fmt_mark != 0) {
                // Advanced Track Changes Options › Formatting (§17.13.5.31 rPrChange).
                if !plain(&c.info.author) {
                    let color = marks
                        .fmt_color
                        .unwrap_or_else(|| author_color(&c.info.author));
                    st.color = color;
                    match marks.fmt_mark {
                        3 => st.underline = Underline::Single,
                        4 => st.underline = Underline::Double,
                        5 => st.strike = true,
                        6 => st.double_strike = true,
                        _ => {}
                    }
                }
            }
        }
        V::Final => {
            if rp.del.is_some() {
                st.hidden = true;
            }
        }
        V::Original => {
            if rp.ins.is_some() {
                st.hidden = true;
            }
        }
    }
    st
}

/// Deletion mark `code` of [`crate::MarkFilter::del_mark`] on a deleted run's style.
fn apply_del_mark(st: &mut RunStyle, code: u8) {
    st.strike = false;
    st.double_strike = false;
    match code {
        2 => st.double_strike = true,
        3 => st.hidden = true,
        // Colour only, bold / italic (the face, [`revision_props`]), caret / hash (one symbol,
        // [`deletion_symbol`]).
        1 | 6..=9 => {}
        4 => st.underline = Underline::Single,
        5 => st.underline = Underline::Double,
        _ => st.strike = true,
    }
}

/// Insertion mark `code` of [`crate::MarkFilter::ins_mark`] on an inserted run's style
/// (`own` = the run's colour, kept when insertions are not marked).
fn apply_ins_mark(st: &mut RunStyle, code: u8, own: Color) {
    st.underline = Underline::None;
    match code {
        1 => {
            st.revision = None;
            st.color = own;
        }
        2 | 5 | 6 => {}
        3 => st.underline = Underline::Double,
        4 => st.strike = true,
        _ => st.underline = Underline::Single,
    }
}

/// The symbol a deleted run shows instead of its text in the markup view when deletions are
/// marked with a caret (`^`) or a hash (`#`) (Advanced Track Changes Options).
#[must_use]
pub fn deletion_symbol(
    rp: &RunProps,
    view: crate::RevisionView,
    marks: &crate::MarkFilter,
) -> Option<&'static str> {
    if view != crate::RevisionView::Markup || marks.hide_ins_del || marks.deletions_in_balloons {
        return None;
    }
    let d = rp.del.as_ref()?;
    if marks.hides(&d.info.author) {
        return None;
    }
    let code = if d.moved && !marks.no_moves {
        marks.move_from_mark.unwrap_or(2)
    } else {
        marks.del_mark
    };
    match code {
        8 => Some("^"),
        9 => Some("#"),
        _ => None,
    }
}

/// Run properties as the markup shows them: insertions, deletions, moves or formatting
/// changes marked bold / italic by the Advanced Track Changes Options make the run bold /
/// italic (the face changes, so this goes before [`run_style`]); `None` = unchanged.
#[must_use]
pub fn revision_props(
    rp: &RunProps,
    view: crate::RevisionView,
    marks: &crate::MarkFilter,
) -> Option<RunProps> {
    if view != crate::RevisionView::Markup || marks.hide_ins_del {
        return None;
    }
    let code = if let Some(d) = &rp.del {
        if marks.hides(&d.info.author) || marks.deletions_in_balloons {
            return None;
        }
        match (
            d.moved && !marks.no_moves,
            marks.move_from_mark,
            marks.del_mark,
        ) {
            (true, Some(6), _) | (false, _, 6) => 1,
            (true, Some(7), _) | (false, _, 7) => 2,
            _ => 0,
        }
    } else if let Some(i) = &rp.ins {
        if marks.hides(&i.info.author) {
            return None;
        }
        match (
            i.moved && !marks.no_moves,
            marks.move_to_mark,
            marks.ins_mark,
        ) {
            (true, Some(5), _) | (false, _, 5) => 1,
            (true, Some(6), _) | (false, _, 6) => 2,
            _ => 0,
        }
    } else if let Some(c) = &rp.change {
        if marks.hides(&c.info.author) {
            return None;
        }
        marks.fmt_mark.min(3)
    } else {
        0
    };
    let mut out = rp.clone();
    match code {
        1 => out.bold = Some(true),
        2 => out.italic = Some(true),
        _ => return None,
    }
    Some(out)
}
pub use bo_model::list_counters::ListCounters;

/// Advance the counter for `n`: the label text, its run properties and what follows it.
pub fn next_label(
    lists: &mut ListCounters,
    doc: &Document,
    n: NumRef,
) -> Option<(String, RunProps, String)> {
    let (label, rpr, suffix) = file_label(lists, doc, n)?;
    let label = symbol_font_text(&label, rpr.font.as_deref());
    Some((label, rpr, suffix))
}

/// [`next_label`] with the text as the file has it: the signs of a symbol font are drawn with
/// that font where it is installed.
pub(crate) fn file_label(
    lists: &mut ListCounters,
    doc: &Document,
    n: NumRef,
) -> Option<(String, RunProps, String)> {
    let (label, level) = lists.next(&doc.numbering, n)?;
    Some((label, level.rpr.clone(), level.suffix.clone()))
}

/// How the number of a list level stands at the first line's indent (§17.9.7 lvlJc).
pub(crate) fn label_align(doc: &Document, n: NumRef) -> bo_model::Alignment {
    let level = || {
        let num = doc.numbering.nums.iter().find(|x| x.id == n.num_id)?;
        let mut lists = doc.numbering.abstracts.iter();
        let list = lists.find(|a| a.id == num.abstract_id)?;
        list.levels.iter().find(|l| l.ilvl == n.ilvl)
    };
    level().map(|l| l.align).unwrap_or_default()
}

/// The picture a list level shows instead of its text (§17.9.9 lvlPicBulletId), for a label
/// in `size` pt text. Measured (layout round 18, 14 pictures at 7 sizes): one that has its
/// natural size in the file is `size` − 2 pt high; another stated size scales it.
pub(crate) fn label_picture(doc: &Document, n: NumRef, size: f32) -> Option<bo_model::Image> {
    let num = doc.numbering.nums.iter().find(|x| x.id == n.num_id)?;
    let list = doc.numbering.abstracts.iter();
    let list = list.clone().find(|a| a.id == num.abstract_id)?;
    let p = list.levels.iter().find(|l| l.ilvl == n.ilvl)?;
    let p = p.picture.as_deref()?;
    let (w, h) = (p.width.to_pt(), p.height.to_pt());
    let data = doc.media.get(&p.media)?;
    let natural = crate::page_fill::image_points(data).map_or(h, |s| s.1);
    let scale = (size - 2.0) / natural;
    if !scale.is_finite() || scale <= 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    // A picture stated far too large for its data stays drawable (1584 pt: the largest page).
    let scale = scale.min(1584.0 / w.max(h));
    Some(bo_model::Image {
        media: p.media.clone(),
        width: bo_model::Emu::from_pt(w * scale),
        height: bo_model::Emu::from_pt(h * scale),
        anchor: None,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        ole: None,
        label: None,
        src: None,
    })
}

/// Bullets written in a symbol font's private-use range (U+F020–U+F0FF, ECMA-376 Part 1
/// §17.3.3.30 `w:sym` / §17.9.11 `lvlText`), e.g. the usual U+F0B7 of the Symbol font,
/// show as their standard Unicode characters: the bundled fonts have no glyph there.
pub(crate) fn symbol_font_text(text: &str, font: Option<&str>) -> String {
    if !text.chars().any(|c| ('\u{F020}'..='\u{F0FF}').contains(&c)) {
        return text.to_owned();
    }
    let font = font.map(str::to_ascii_lowercase);
    let sign: fn(u32) -> char = match font.as_deref() {
        Some("wingdings 2") => wingdings2_sign,
        Some(f) if f.contains("wingdings") => wingdings_sign,
        Some("symbol") => symbol_sign,
        // The Symbol font's bullet is the usual one.
        _ => |b| match b {
            0xA7..=0xAA | 0xB0 | 0x2D => symbol_sign(b),
            0x20..=0x7E => char::from_u32(b).unwrap_or('\u{2022}'),
            _ => '\u{2022}',
        },
    };
    let own = |c: char| {
        u32::from(c)
            .checked_sub(0xF000)
            .filter(|b| (0x20..=0xFF).contains(b))
    };
    text.chars().map(|c| own(c).map_or(c, sign)).collect()
}

/// [`symbol_font_text`] with a plainer sign where no font at hand has the nearest one: the
/// bundled fonts have no heavy check mark, for one.
pub(crate) fn shown_signs(
    fonts: &mut FontManager,
    face: FaceId,
    text: &str,
    font: Option<&str>,
) -> String {
    let plainer = |c: char| match c {
        '\u{2714}' => '\u{2713}',              // check mark
        '\u{2717}' => '\u{00D7}',              // multiplication sign
        '\u{27A2}' => '\u{2023}',              // triangular bullet
        '\u{2794}' => '\u{2192}',              // rightwards arrow
        '\u{2756}' => '\u{25C6}',              // black diamond
        '\u{2751}' | '\u{2752}' => '\u{25A1}', // white square
        _ => c,
    };
    let mut shown = |c: char| {
        let own = c.to_string();
        let at = fonts.itemize(face, &own).first().map_or(face, |r| r.1);
        fonts.has_glyph(at, c)
    };
    symbol_font_text(text, font)
        .chars()
        .map(|c| {
            let other = plainer(c);
            if other == c || shown(c) {
                c
            } else {
                other
            }
        })
        .collect()
}

/// The Unicode character nearest to a sign of the Wingdings font.
fn wingdings_sign(b: u32) -> char {
    match b {
        0x28 => '\u{260E}',        // black telephone
        0x4A => '\u{263A}',        // white smiling face
        0x4C => '\u{2639}',        // white frowning face
        0x6C => '\u{25CF}',        // black circle
        0x6E => '\u{25A0}',        // black square
        0x6F | 0xA8 => '\u{25A1}', // white square
        0x71 => '\u{2751}',        // lower right shadowed white square
        0x72 => '\u{2752}',        // upper right shadowed white square
        0x75 => '\u{25C6}',        // black diamond
        0x76 => '\u{2756}',        // black diamond minus white x
        0x78 => '\u{2327}',        // x in a rectangle box
        0xA4 => '\u{25C9}',        // fisheye
        0xA5 => '\u{25CE}',        // bullseye
        0xA7 => '\u{25AA}',        // black small square
        0xAB => '\u{2605}',        // black star
        0xD8 => '\u{27A2}',        // three-d top-lighted rightwards arrowhead
        0xDF => '\u{2190}',        // leftwards arrow
        0xE0 => '\u{2192}',        // rightwards arrow
        0xE1 => '\u{2191}',        // upwards arrow
        0xE2 => '\u{2193}',        // downwards arrow
        0xE8 => '\u{2794}',        // heavy wide-headed rightwards arrow
        0xEF => '\u{21E6}',        // leftwards white arrow
        0xF0 => '\u{21E8}',        // rightwards white arrow
        0xF1 => '\u{21E7}',        // upwards white arrow
        0xF2 => '\u{21E9}',        // downwards white arrow
        0xFB => '\u{2717}',        // ballot x
        0xFC => '\u{2714}',        // heavy check mark
        0xFD => '\u{2612}',        // ballot box with x
        0xFE => '\u{2611}',        // ballot box with check
        _ => '\u{2022}',
    }
}

/// The Unicode character nearest to a sign of the Wingdings 2 font.
fn wingdings2_sign(b: u32) -> char {
    match b {
        0x4F => '\u{2717}',               // ballot x
        0x50 => '\u{2713}',               // check mark
        0x51 | 0x53 | 0x54 => '\u{2612}', // ballot box with x
        0x52 => '\u{2611}',               // ballot box with check
        0xA3 => '\u{25A1}',               // white square
        _ => '\u{2022}',
    }
}

/// A character of the Symbol font (its published encoding vector).
fn symbol_sign(b: u32) -> char {
    match b {
        0x22 => '\u{2200}', // for all
        0x24 => '\u{2203}', // there exists
        0x27 => '\u{220B}', // contains as member
        0x2A => '\u{2217}', // asterisk operator
        0x2D => '\u{2212}', // minus sign
        0x40 => '\u{2245}', // approximately equal to
        0x41 => '\u{0391}', // greek capital letter alpha
        0x42 => '\u{0392}', // greek capital letter beta
        0x43 => '\u{03A7}', // greek capital letter chi
        0x44 => '\u{0394}', // greek capital letter delta
        0x45 => '\u{0395}', // greek capital letter epsilon
        0x46 => '\u{03A6}', // greek capital letter phi
        0x47 => '\u{0393}', // greek capital letter gamma
        0x48 => '\u{0397}', // greek capital letter eta
        0x49 => '\u{0399}', // greek capital letter iota
        0x4A => '\u{03D1}', // greek theta symbol
        0x4B => '\u{039A}', // greek capital letter kappa
        0x4C => '\u{039B}', // greek capital letter lamda
        0x4D => '\u{039C}', // greek capital letter mu
        0x4E => '\u{039D}', // greek capital letter nu
        0x4F => '\u{039F}', // greek capital letter omicron
        0x50 => '\u{03A0}', // greek capital letter pi
        0x51 => '\u{0398}', // greek capital letter theta
        0x52 => '\u{03A1}', // greek capital letter rho
        0x53 => '\u{03A3}', // greek capital letter sigma
        0x54 => '\u{03A4}', // greek capital letter tau
        0x55 => '\u{03A5}', // greek capital letter upsilon
        0x56 => '\u{03C2}', // greek small letter final sigma
        0x57 => '\u{03A9}', // greek capital letter omega
        0x58 => '\u{039E}', // greek capital letter xi
        0x59 => '\u{03A8}', // greek capital letter psi
        0x5A => '\u{0396}', // greek capital letter zeta
        0x5C => '\u{2234}', // therefore
        0x5E => '\u{22A5}', // up tack
        0x61 => '\u{03B1}', // greek small letter alpha
        0x62 => '\u{03B2}', // greek small letter beta
        0x63 => '\u{03C7}', // greek small letter chi
        0x64 => '\u{03B4}', // greek small letter delta
        0x65 => '\u{03B5}', // greek small letter epsilon
        0x66 => '\u{03C6}', // greek small letter phi
        0x67 => '\u{03B3}', // greek small letter gamma
        0x68 => '\u{03B7}', // greek small letter eta
        0x69 => '\u{03B9}', // greek small letter iota
        0x6A => '\u{03D5}', // greek phi symbol
        0x6B => '\u{03BA}', // greek small letter kappa
        0x6C => '\u{03BB}', // greek small letter lamda
        0x6D => '\u{03BC}', // greek small letter mu
        0x6E => '\u{03BD}', // greek small letter nu
        0x6F => '\u{03BF}', // greek small letter omicron
        0x70 => '\u{03C0}', // greek small letter pi
        0x71 => '\u{03B8}', // greek small letter theta
        0x72 => '\u{03C1}', // greek small letter rho
        0x73 => '\u{03C3}', // greek small letter sigma
        0x74 => '\u{03C4}', // greek small letter tau
        0x75 => '\u{03C5}', // greek small letter upsilon
        0x76 => '\u{03D6}', // greek pi symbol
        0x77 => '\u{03C9}', // greek small letter omega
        0x78 => '\u{03BE}', // greek small letter xi
        0x79 => '\u{03C8}', // greek small letter psi
        0x7A => '\u{03B6}', // greek small letter zeta
        0x7E => '\u{223C}', // tilde operator
        0xA1 => '\u{03D2}', // greek upsilon with hook symbol
        0xA2 => '\u{2032}', // prime
        0xA3 => '\u{2264}', // less-than or equal to
        0xA4 => '\u{2044}', // fraction slash
        0xA5 => '\u{221E}', // infinity
        0xA6 => '\u{0192}', // latin small letter f with hook
        0xA7 => '\u{2663}', // black club suit
        0xA8 => '\u{2666}', // black diamond suit
        0xA9 => '\u{2665}', // black heart suit
        0xAA => '\u{2660}', // black spade suit
        0xAB => '\u{2194}', // left right arrow
        0xAC => '\u{2190}', // leftwards arrow
        0xAD => '\u{2191}', // upwards arrow
        0xAE => '\u{2192}', // rightwards arrow
        0xAF => '\u{2193}', // downwards arrow
        0xB0 => '\u{00B0}', // degree sign
        0xB1 => '\u{00B1}', // plus-minus sign
        0xB2 => '\u{2033}', // double prime
        0xB3 => '\u{2265}', // greater-than or equal to
        0xB4 => '\u{00D7}', // multiplication sign
        0xB5 => '\u{221D}', // proportional to
        0xB6 => '\u{2202}', // partial differential
        0xB8 => '\u{00F7}', // division sign
        0xB9 => '\u{2260}', // not equal to
        0xBA => '\u{2261}', // identical to
        0xBB => '\u{2248}', // almost equal to
        0xBC => '\u{2026}', // horizontal ellipsis
        0xBF => '\u{21B5}', // downwards arrow with corner leftwards
        0xC0 => '\u{2135}', // alef symbol
        0xC1 => '\u{2111}', // black-letter capital i
        0xC2 => '\u{211C}', // black-letter capital r
        0xC3 => '\u{2118}', // script capital p
        0xC4 => '\u{2297}', // circled times
        0xC5 => '\u{2295}', // circled plus
        0xC6 => '\u{2205}', // empty set
        0xC7 => '\u{2229}', // intersection
        0xC8 => '\u{222A}', // union
        0xC9 => '\u{2283}', // superset of
        0xCA => '\u{2287}', // superset of or equal to
        0xCB => '\u{2284}', // not a subset of
        0xCC => '\u{2282}', // subset of
        0xCD => '\u{2286}', // subset of or equal to
        0xCE => '\u{2208}', // element of
        0xCF => '\u{2209}', // not an element of
        0xD0 => '\u{2220}', // angle
        0xD1 => '\u{2207}', // nabla
        0xD2 => '\u{00AE}', // registered sign
        0xD3 => '\u{00A9}', // copyright sign
        0xD4 => '\u{2122}', // trade mark sign
        0xD5 => '\u{220F}', // n-ary product
        0xD6 => '\u{221A}', // square root
        0xD7 => '\u{22C5}', // dot operator
        0xD8 => '\u{00AC}', // not sign
        0xD9 => '\u{2227}', // logical and
        0xDA => '\u{2228}', // logical or
        0xDB => '\u{21D4}', // left right double arrow
        0xDC => '\u{21D0}', // leftwards double arrow
        0xDD => '\u{21D1}', // upwards double arrow
        0xDE => '\u{21D2}', // rightwards double arrow
        0xDF => '\u{21D3}', // downwards double arrow
        0xE0 => '\u{25CA}', // lozenge
        0xE5 => '\u{2211}', // n-ary summation
        0xF2 => '\u{222B}', // integral
        0x20..=0x7E => char::from_u32(b).unwrap_or('\u{2022}'),
        _ => '\u{2022}',
    }
}

#[cfg(test)]
mod symbol_font_tests {
    use super::symbol_font_text;

    #[test]
    fn private_use_bullets_become_unicode() {
        assert_eq!(symbol_font_text("\u{F0B7}", Some("Symbol")), "\u{2022}");
        assert_eq!(symbol_font_text("\u{F0A7}", Some("Wingdings")), "\u{25AA}");
        assert_eq!(symbol_font_text("\u{F0D8}", Some("Wingdings")), "\u{27A2}");
        assert_eq!(symbol_font_text("o", Some("Courier New")), "o");
        assert_eq!(symbol_font_text("%1.", None), "%1.");
        assert_eq!(
            symbol_font_text("\u{F0FE}\u{F0A8}", Some("Wingdings")),
            "\u{2611}\u{25A1}"
        );
        assert_eq!(
            symbol_font_text("\u{F061}\u{F0B3}", Some("Symbol")),
            "\u{03B1}\u{2265}"
        );
        assert_eq!(symbol_font_text("\u{F061}", None), "a");
    }
}

#[cfg(test)]
mod list_counter_tests {
    use super::ListCounters;
    use bo_model::{Document, Num, NumFormat, NumRef};

    /// A decimal list with level texts `%1.`, `%1.%2.`, `%1.%2.%3.` and letter / roman
    /// formats on levels 2 and 3.
    fn doc() -> (Document, i32) {
        let mut d = Document::default();
        let id = d.numbering.add_simple_list(false);
        let a = &mut d.numbering.abstracts[0];
        a.levels[1].text = "%1.%2.".into();
        a.levels[2].text = "%1.%2.%3.".into();
        (d, id)
    }

    fn labels(d: &Document, seq: &[(i32, u8)]) -> Vec<String> {
        let mut c = ListCounters::default();
        seq.iter()
            .map(|&(num_id, ilvl)| {
                c.next(&d.numbering, NumRef { num_id, ilvl })
                    .map(|l| l.0)
                    .unwrap_or_default()
            })
            .collect()
    }

    /// §17.9.26 startOverride at level 2: the new list instance restarts level 2 only,
    /// level 1 goes on (3. → 3.e. not 1.e.).
    #[test]
    fn restart_at_level_two_keeps_upper_counters() {
        let (mut d, id) = doc();
        d.numbering.nums.push(Num {
            id: id + 1,
            abstract_id: 0,
            start_overrides: vec![(1, 5)],
        });
        let got = labels(
            &d,
            &[
                (id, 0),
                (id, 0),
                (id, 0),
                (id, 1),
                (id + 1, 1),
                (id + 1, 1),
                (id + 1, 0),
            ],
        );
        assert_eq!(got, ["1.", "2.", "3.", "3.a.", "3.e.", "3.f.", "4."]);
    }

    /// An override of level 1 still restarts the whole list.
    #[test]
    fn restart_at_level_one_restarts_everything() {
        let (mut d, id) = doc();
        d.numbering.nums.push(Num {
            id: id + 1,
            abstract_id: 0,
            start_overrides: vec![(0, 1)],
        });
        let got = labels(&d, &[(id, 0), (id, 1), (id + 1, 0), (id + 1, 1)]);
        assert_eq!(got, ["1.", "1.a.", "1.", "1.a."]);
    }

    /// §17.9.10 lvlRestart: level 3 restarting only after level 1 keeps counting across
    /// level-2 items; `0` never restarts; the default restarts under each upper item.
    #[test]
    fn restart_after_level() {
        let (mut d, id) = doc();
        let seq = [
            (id, 0),
            (id, 1),
            (id, 2),
            (id, 2),
            (id, 1),
            (id, 2),
            (id, 0),
            (id, 1),
            (id, 2),
        ];
        assert_eq!(
            labels(&d, &seq),
            ["1.", "1.a.", "1.a.i.", "1.a.ii.", "1.b.", "1.b.i.", "2.", "2.a.", "2.a.i."]
        );
        d.numbering.abstracts[0].levels[2].restart = Some(1);
        assert_eq!(
            labels(&d, &seq),
            ["1.", "1.a.", "1.a.i.", "1.a.ii.", "1.b.", "1.b.iii.", "2.", "2.a.", "2.a.i."]
        );
        d.numbering.abstracts[0].levels[2].restart = Some(0);
        assert_eq!(
            labels(&d, &seq),
            ["1.", "1.a.", "1.a.i.", "1.a.ii.", "1.b.", "1.b.iii.", "2.", "2.a.", "2.a.iv."]
        );
    }

    /// §17.9.4 isLgl: the level's text shows every number as a decimal; other levels keep
    /// their own formats.
    #[test]
    fn legal_style_numbers_are_decimal() {
        let (mut d, id) = doc();
        d.numbering.abstracts[0].levels[0].format = NumFormat::UpperRoman;
        d.numbering.abstracts[0].levels[2].is_lgl = true;
        let got = labels(&d, &[(id, 0), (id, 0), (id, 1), (id, 2), (id, 2)]);
        assert_eq!(got, ["I.", "II.", "II.a.", "2.1.1.", "2.1.2."]);
        // A number with a leading zero keeps it.
        d.numbering.abstracts[0].levels[1].format = NumFormat::DecimalZero;
        d.numbering.abstracts[0].levels[1].is_lgl = true;
        assert_eq!(labels(&d, &[(id, 0), (id, 1)]), ["I.", "1.01."]);
    }
}

#[cfg(test)]
mod tests {
    /// §17.3.2.42 vertAlign: the font's own offsets bound the measured ones.
    #[test]
    fn letters_are_raised_no_more_than_their_font_says() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let mut fonts = bo_text::FontManager::new();
        fonts.add_fonts_from_dir(&dir);
        let face = fonts.resolve("Times New Roman", false, false).unwrap();
        let mut info = fonts.info(face).clone();
        info.units_per_em = 2048;
        for (own, up, down) in [
            ((928, 292), 0.34, 0.085),   // Times New Roman
            ((503, 155), 0.2456, 0.085), // Cambria
            ((559, 0), 0.273, 0.0),      // Palatino Linotype
            ((0, 0), 0.34, 0.085),       // no table
        ] {
            info.script_offsets = own;
            let got = super::script_offsets(&info);
            assert!(
                (got.0 - up).abs() < 0.001 && (got.1 - down).abs() < 1e-6,
                "{own:?} {got:?}"
            );
        }
    }
}
