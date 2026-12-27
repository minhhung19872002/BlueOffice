//! How a `.xls` workbook looks ([MS-XLS]): fonts, cell formats and styles of the globals
//! substream, and of each sheet its columns, rows, merged cells, view, links and page setup.
//!
//! Colours outside the palette, theme colours and gradients are in the XFExt records that
//! follow the formats.

use crate::bytes::{f64_at, i16_at, latin1, slice, u16_at, u32_at, u8_at, utf16};
use crate::filters::XlsFilter;
use crate::look::{
    corner, edge, first_fills, font_scheme, from_palette, gradient_fill, intern, pane,
    pattern_fill, protection, rgb, select, tint, twips, underline, vertical_position, Align,
};
use crate::protect::SheetProtection;
use crate::rules::XlsRules;
use crate::sheet::{builtin_format, Lost};
use crate::xls::{
    records, short_xl_unicode_string, xl_unicode_string, Rec, BOF, CONTINUE, EOF, FONT, OBJ, XF,
};
use crate::xls_formula::FormulaCtx;
use crate::xls_table::Tables;
use crate::Result;
use bo_model::sheet::{
    Border, CellRange, CellRef, CellStyle, CellXf, ColInfo, Dxf, Font, Hyperlink, NumFmt,
    PageMargins, PageSetup, PaneState, RowInfo, SheetColor, SheetView, Stylesheet, Worksheet,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

// [MS-XLS] §2.3 record numbers.
const PALETTE: u16 = 0x0092;
const STYLE: u16 = 0x0293;
const STYLE_EXT: u16 = 0x0892;
const XF_EXT: u16 = 0x087D;
const THEME: u16 = 0x0896;
const CONTINUE_FRT12: u16 = 0x087F;
const WINDOW1: u16 = 0x003D;
const HEADER: u16 = 0x0014;
const FOOTER: u16 = 0x0015;
const VERTICAL_BREAKS: u16 = 0x001A;
const HORIZONTAL_BREAKS: u16 = 0x001B;
const SELECTION: u16 = 0x001D;
const LEFT_MARGIN: u16 = 0x0026;
const RIGHT_MARGIN: u16 = 0x0027;
const TOP_MARGIN: u16 = 0x0028;
const BOTTOM_MARGIN: u16 = 0x0029;
const PRINT_ROW_COL: u16 = 0x002A;
const PRINT_GRID: u16 = 0x002B;
const PANE: u16 = 0x0041;
const DEF_COL_WIDTH: u16 = 0x0055;
const COL_INFO: u16 = 0x007D;
const WS_BOOL: u16 = 0x0081;
const H_CENTER: u16 = 0x0083;
const V_CENTER: u16 = 0x0084;
const STANDARD_WIDTH: u16 = 0x0099;
const SCL: u16 = 0x00A0;
const SETUP: u16 = 0x00A1;
const MERGE_CELLS: u16 = 0x00E5;
const HLINK: u16 = 0x01B8;
const HLINK_TOOLTIP: u16 = 0x0800;
const ROW: u16 = 0x0208;
const DEFAULT_ROW_HEIGHT: u16 = 0x0225;
const WINDOW2: u16 = 0x023E;
const SHEET_EXT: u16 = 0x0862;
const HEADER_FOOTER: u16 = 0x089C;
const PLV: u16 = 0x088B;
// Records of rules, and of parts that are not read yet.
const AUTO_FILTER_INFO: u16 = 0x009D;
const SX_VIEW: u16 = 0x00B0;
const COND_FMT: u16 = 0x01B0;
const COND_FMT12: u16 = 0x0879;
const CF: u16 = 0x01B1;
const CF12: u16 = 0x087A;
const CF_EX: u16 = 0x087B;
const DV: u16 = 0x01BE;

/// Most formats and fonts taken from a file; the format allows 4,050 and fewer fonts.
const MAX_XFS: usize = 8192;
const MAX_FONTS: usize = 4096;
/// Most bytes of a theme.
const MAX_THEME: usize = 16 << 20;
/// Rows and columns of a `.xls` sheet.
const COLS: u32 = 256;

/// §2.4.353 XF as in the file.
#[derive(Debug, Clone, Default)]
struct RawXf {
    font: u16,
    format: u16,
    flags: u16,
    data: [u8; 14],
}

#[derive(Debug, Clone)]
struct RawStyle {
    xf: u16,
    style: CellStyle,
}

/// The records of the globals substream that say how cells look.
#[derive(Debug, Default)]
pub(crate) struct RawLook {
    fonts: Vec<RawFont>,
    xfs: Vec<RawXf>,
    /// Colours 8 to 63, when the workbook has its own.
    palette: Vec<SheetColor>,
    ext: HashMap<u16, Vec<Ext>>,
    styles: Vec<RawStyle>,
    theme: Vec<u8>,
    in_theme: bool,
    /// The sheet shown first.
    active: u16,
}

#[derive(Debug, Clone)]
struct RawFont {
    font: Font,
    color: u16,
}

#[derive(Debug, Clone)]
enum Ext {
    Color(u16, SheetColor),
    Gradient(bo_model::sheet::Fill),
    Scheme(u8),
    Indent(u16),
}

/// The looks in the terms of the model.
#[derive(Debug, Default)]
pub(crate) struct Look {
    pub styles: Stylesheet,
    /// `cellXfs` index of each XF record.
    pub cells: Vec<u32>,
    /// The fonts by their number in the file (§2.4.122; there is no font 4).
    pub fonts: Vec<Font>,
    /// Colours 8 to 63, when the workbook has its own.
    pub palette: Vec<SheetColor>,
    /// The sheet shown first.
    pub active: u16,
    /// The theme part, when the workbook has its own.
    pub theme: Option<Vec<u8>>,
}

impl Look {
    /// The `cellXfs` index of the format `ixfe`.
    pub fn style(&self, ixfe: u16) -> u32 {
        self.cells.get(usize::from(ixfe)).copied().unwrap_or(0)
    }

    pub fn font(&self, ifnt: u16) -> Option<&Font> {
        self.fonts
            .get(usize::from(ifnt) - usize::from(ifnt > 4))
            .filter(|_| ifnt != 4)
    }
}

/// §2.4.122 Font; what a damaged record lacks keeps its default.
fn read_font(d: &[u8]) -> RawFont {
    let at = |off| u16_at(d, off).unwrap_or(0);
    let flags = at(2);
    let name = short_xl_unicode_string(d, 14).unwrap_or_default();
    RawFont {
        color: u16_at(d, 4).unwrap_or(0x7FFF),
        font: Font {
            name: Some(name).filter(|n| !n.is_empty()),
            size: twips(at(0)).filter(|s| *s >= 1.0),
            italic: flags & 0x02 != 0,
            strike: flags & 0x08 != 0,
            outline: flags & 0x10 != 0,
            shadow: flags & 0x20 != 0,
            condense: flags & 0x40 != 0,
            extend: flags & 0x80 != 0,
            bold: at(6) >= 600,
            vert_align: vertical_position(at(8)),
            underline: underline(u8_at(d, 10).unwrap_or(0)),
            family: u8_at(d, 11).ok().filter(|f| *f != 0).map(u32::from),
            charset: u8_at(d, 12).ok().filter(|c| *c > 1).map(u32::from),
            ..Font::default()
        },
    }
}

/// FullColorExt: what kind of colour, its tint, its value.
fn ext_color(d: &[u8], off: usize) -> Option<SheetColor> {
    let value = slice(d, off + 4, 4).ok()?;
    let mut c = match u16_at(d, off).ok()? {
        0 => SheetColor {
            auto: true,
            ..SheetColor::default()
        },
        1 => SheetColor {
            indexed: u32_at(value, 0).ok(),
            ..SheetColor::default()
        },
        2 => rgb(value[0], value[1], value[2]),
        3 => SheetColor {
            theme: u32_at(value, 0).ok().filter(|t| *t < 12),
            ..SheetColor::default()
        },
        _ => return None,
    };
    c.tint = tint(i16_at(d, off + 2).unwrap_or(0));
    Some(c)
}

/// XFPropGradient and its stops.
fn ext_gradient(d: &[u8]) -> Option<bo_model::sheet::Fill> {
    let kind = u32_at(d, 0).ok()?;
    let v = |k: usize| f64_at(d, 4 + 8 * k).ok();
    let sides = [v(1)?, v(2)?, v(3)?, v(4)?];
    let count = u32_at(d, 44).ok()?.min(256) as usize;
    let mut stops = Vec::new();
    for k in 0..count {
        let at = 48 + 22 * k;
        let value = slice(d, at + 2, 4).ok()?;
        let mut color = match u16_at(d, at).ok()? {
            1 => SheetColor {
                indexed: u32_at(value, 0).ok(),
                ..SheetColor::default()
            },
            2 => rgb(value[0], value[1], value[2]),
            3 => SheetColor {
                theme: u32_at(value, 0).ok().filter(|t| *t < 12),
                ..SheetColor::default()
            },
            _ => SheetColor {
                auto: true,
                ..SheetColor::default()
            },
        };
        let shade = f64_at(d, at + 14).ok()?;
        color.tint = Some(shade).filter(|t| t.is_finite() && *t != 0.0 && t.abs() <= 1.0);
        let place = f64_at(d, at + 6).ok()?;
        if (0.0..=1.0).contains(&place) {
            stops.push((place, color));
        }
    }
    Some(gradient_fill(kind, v(0)?, sides, stops))
}

/// The ExtProps of a record: their count, then kind, size and value of each.
fn ext_props(d: &[u8], off: usize) -> Vec<Ext> {
    let count = u16_at(d, off).unwrap_or(0);
    let mut out = Vec::new();
    let mut at = off + 2;
    for _ in 0..count.min(64) {
        let (Ok(kind), Ok(cb)) = (u16_at(d, at), u16_at(d, at + 2)) else {
            break;
        };
        let Some(len) = usize::from(cb).checked_sub(4) else {
            break;
        };
        let Ok(body) = slice(d, at + 4, len) else {
            break;
        };
        out.extend(match kind {
            4 | 5 | 7..=11 | 13 => ext_color(body, 0).map(|c| Ext::Color(kind, c)),
            6 => ext_gradient(body).map(Ext::Gradient),
            14 => u8_at(body, 0).ok().map(Ext::Scheme),
            15 => u16_at(body, 0).ok().map(Ext::Indent),
            _ => None,
        });
        at += 4 + len;
    }
    out
}

/// The colours among the ExtProps at `off`.
pub(crate) fn ext_colors(d: &[u8], off: usize) -> Vec<(u16, SheetColor)> {
    let props = ext_props(d, off).into_iter();
    props
        .filter_map(|p| match p {
            Ext::Color(kind, c) => Some((kind, c)),
            _ => None,
        })
        .collect()
}

/// §2.4.355 XFExt: the format it belongs to and its properties.
fn read_ext(d: &[u8]) -> Option<(u16, Vec<Ext>)> {
    Some((u16_at(d, 14).ok()?, ext_props(d, 18)))
}

/// Names of the built-in styles of §2.4.269 Style that have no StyleExt.
fn builtin_style(id: u8, level: u8) -> String {
    match id {
        1 => format!("RowLevel_{}", u32::from(level) + 1),
        2 => format!("ColLevel_{}", u32::from(level) + 1),
        3 => "Comma".into(),
        4 => "Currency".into(),
        5 => "Percent".into(),
        6 => "Comma [0]".into(),
        7 => "Currency [0]".into(),
        8 => "Hyperlink".into(),
        9 => "Followed Hyperlink".into(),
        _ => "Normal".into(),
    }
}

impl RawLook {
    /// Takes in a record of the globals substream.
    pub fn record(&mut self, rec: Rec<'_>) {
        let d = rec.data;
        let goes_on = matches!(rec.typ, CONTINUE | CONTINUE_FRT12);
        if self.in_theme && goes_on {
            let part = if rec.typ == CONTINUE {
                d
            } else {
                d.get(12..).unwrap_or_default()
            };
            if self.theme.len() + part.len() <= MAX_THEME {
                self.theme.extend_from_slice(part);
            }
            return;
        }
        self.in_theme = false;
        match rec.typ {
            FONT if self.fonts.len() < MAX_FONTS => self.fonts.push(read_font(d)),
            XF if self.xfs.len() < MAX_XFS => {
                let mut xf = RawXf {
                    font: u16_at(d, 0).unwrap_or(0),
                    format: u16_at(d, 2).unwrap_or(0),
                    flags: u16_at(d, 4).unwrap_or(1),
                    ..RawXf::default()
                };
                for (to, from) in xf.data.iter_mut().zip(d.iter().skip(6)) {
                    *to = *from;
                }
                self.xfs.push(xf);
            }
            XF_EXT => {
                if let Some((ixfe, ext)) = read_ext(d) {
                    self.ext.insert(ixfe, ext);
                }
            }
            PALETTE => {
                let n = usize::from(u16_at(d, 0).unwrap_or(0)).min(56);
                let colors = d.get(2..).unwrap_or_default().chunks_exact(4);
                self.palette = colors.take(n).map(|c| rgb(c[0], c[1], c[2])).collect();
            }
            STYLE if self.styles.len() < MAX_XFS => {
                let head = u16_at(d, 0).unwrap_or(0);
                let mut style = CellStyle::default();
                if head & 0x8000 != 0 {
                    let (id, level) = (u8_at(d, 2).unwrap_or(0), u8_at(d, 3).unwrap_or(0));
                    style.name = builtin_style(id, level);
                    style.builtin_id = Some(u32::from(id));
                    style.i_level = (id == 1 || id == 2).then(|| u32::from(level));
                } else {
                    style.name = xl_unicode_string(d, 2).map(|s| s.0).unwrap_or_default();
                }
                self.styles.push(RawStyle {
                    xf: head & 0x0FFF,
                    style,
                });
            }
            // Follows its Style: fBuiltIn, fHidden, fCustom; the number and the full name.
            STYLE_EXT => {
                if let (Some(s), Ok(flags)) = (self.styles.last_mut(), u8_at(d, 12)) {
                    if flags & 1 != 0 {
                        s.style.builtin_id = u8_at(d, 14).ok().map(u32::from);
                    }
                    s.style.hidden = flags & 2 != 0;
                    s.style.custom_builtin = flags & 5 == 5;
                    let cch = usize::from(u16_at(d, 16).unwrap_or(0));
                    if let Ok(name) = slice(d, 18, cch * 2) {
                        s.style.name = utf16(name);
                    }
                }
            }
            // The version (0 for a theme of the workbook's own, else that of a standard one),
            // then a package with the theme: in both cases, as desktop spreadsheets write it.
            THEME if d.len() > 16 => {
                self.theme = d.get(16..).unwrap_or_default().to_vec();
                self.in_theme = true;
            }
            WINDOW1 => self.active = u16_at(d, 10).unwrap_or(0),
            _ => {}
        }
    }

    fn color(&self, icv: u16) -> Option<SheetColor> {
        let known = matches!(icv, 0..=65 | 81);
        known.then(|| from_palette(indexed(icv.into()), &self.palette))
    }

    /// The font, fill, border and the rest of one format.
    fn xf(&self, at: usize, xf: &RawXf, fonts: &[Font], out: &mut Stylesheet) -> CellXf {
        let ext = (u16::try_from(at).ok())
            .and_then(|i| self.ext.get(&i))
            .map_or(&[][..], Vec::as_slice);
        let own = |kind: u16, icv: u16| {
            ext.iter()
                .find_map(|e| match e {
                    Ext::Color(k, c) if *k == kind => Some(from_palette(c.clone(), &self.palette)),
                    _ => None,
                })
                .or_else(|| self.color(icv))
        };
        let d = &xf.data;
        let index = usize::from(xf.font) - usize::from(xf.font > 4);
        let mut font = (fonts.get(index).cloned())
            .or_else(|| Stylesheet::default_styles().fonts.first().cloned())
            .unwrap_or_default();
        for e in ext {
            match e {
                Ext::Color(13, _) => font.color = own(13, 0x7FFF).filter(|c| !c.auto),
                Ext::Scheme(v) => font.scheme = font_scheme(*v),
                _ => {}
            }
        }
        let lines = u16::from_le_bytes([d[4], d[5]]);
        let sides = u16::from_le_bytes([d[6], d[7]]);
        let rest = u32::from_le_bytes([d[8], d[9], d[10], d[11]]);
        let fill = u16::from_le_bytes([d[12], d[13]]);
        let icv = |v: u32| (v & 0x7F) as u16;
        let line = |shift: u32| u32::from(lines >> shift) & 0xF;
        let border = Border {
            left: edge(line(0), own(9, sides & 0x7F)),
            right: edge(line(4), own(10, (sides >> 7) & 0x7F)),
            top: edge(line(8), own(7, icv(rest))),
            bottom: edge(line(12), own(8, icv(rest >> 7))),
            diagonal: edge((rest >> 21) & 0xF, own(11, icv(rest >> 14))),
            diagonal_down: sides & 0x4000 != 0,
            diagonal_up: sides & 0x8000 != 0,
            ..Border::default()
        };
        let gradient = ext.iter().find_map(|e| match e {
            Ext::Gradient(g) => Some(g.clone()),
            _ => None,
        });
        let fill = gradient.unwrap_or_else(|| {
            pattern_fill(rest >> 26, own(4, fill & 0x7F), own(5, (fill >> 7) & 0x7F))
        });
        let more_indent = ext.iter().find_map(|e| match e {
            Ext::Indent(v) => Some(u32::from(*v)),
            _ => None,
        });
        let align = Align {
            horizontal: u32::from(d[0] & 7),
            wrap: d[0] & 8 != 0,
            vertical: u32::from(d[0] >> 4 & 7),
            justify_last: d[0] & 0x80 != 0,
            rotation: u32::from(d[1]),
            indent: more_indent.unwrap_or(u32::from(d[2] & 0xF)).min(250),
            shrink: d[2] & 0x10 != 0,
            reading_order: u32::from(d[2] >> 6),
        };
        let cell = xf.flags & 4 == 0;
        let set = |bit: u8| (cell && d[3] & bit != 0).then_some(true);
        CellXf {
            num_fmt_id: u32::from(xf.format),
            font_id: intern(&mut out.fonts, font),
            fill_id: intern(&mut out.fills, fill),
            border_id: intern(&mut out.borders, border),
            xf_id: None,
            apply_number_format: set(0x04),
            apply_font: set(0x08),
            apply_alignment: set(0x10),
            apply_border: set(0x20),
            apply_fill: set(0x40),
            apply_protection: set(0x80),
            quote_prefix: xf.flags & 8 != 0,
            pivot_button: xf.data[13] & 0x40 != 0,
            alignment: align.build(),
            protection: protection(xf.flags & 1 != 0, xf.flags & 2 != 0),
            ..CellXf::default()
        }
    }

    /// Everything in the terms of the model; `formats` are the §2.4.126 Format records.
    pub fn build(self, formats: &HashMap<u16, String>) -> Look {
        let fonts: Vec<Font> = (self.fonts.iter())
            .map(|f| Font {
                color: self.color(f.color),
                ..f.font.clone()
            })
            .collect();
        let mut out = Stylesheet {
            fills: first_fills(),
            borders: vec![Border::default()],
            ..Stylesheet::default()
        };
        // The formats of styles a cell uses, or that are the user's own; Normal is the first.
        let parent = |xf: &RawXf| xf.flags >> 4;
        let is_cell = |xf: &RawXf| xf.flags & 4 == 0;
        let mut wanted: BTreeSet<u16> = (self.xfs.iter().filter(|x| is_cell(x)).map(parent))
            .chain(
                (self.styles.iter())
                    .filter(|s| s.style.builtin_id.is_none())
                    .map(|s| s.xf),
            )
            .collect();
        wanted.insert(0);
        let mut style_at = HashMap::new();
        for (i, xf) in self.xfs.iter().enumerate() {
            let Some(id) = u16::try_from(i).ok().filter(|i| wanted.contains(i)) else {
                continue;
            };
            if !is_cell(xf) {
                let xf = self.xf(i, xf, &fonts, &mut out);
                style_at.insert(id, u32::try_from(out.cell_style_xfs.len()).unwrap_or(0));
                out.cell_style_xfs.push(xf);
            }
        }
        let mut cells = vec![0; self.xfs.len()];
        // Cells without a format of their own have number 15.
        let usual = self.xfs.iter().enumerate().skip(15).take(1);
        let others = self.xfs.iter().enumerate().filter(|(i, _)| *i != 15);
        for (i, xf) in usual.chain(others).filter(|(_, x)| is_cell(x)) {
            let mut made = self.xf(i, xf, &fonts, &mut out);
            made.xf_id = Some(style_at.get(&parent(xf)).copied().unwrap_or(0));
            cells[i] = u32::try_from(out.cell_xfs.len()).unwrap_or(0);
            out.cell_xfs.push(made);
        }
        // §18.8.9 cellStyleXfs: a file without formats of styles still needs the one its cells
        // name in xfId.
        if out.cell_style_xfs.is_empty() {
            let usual = Stylesheet::default_styles();
            out.cell_style_xfs = usual.cell_style_xfs;
            out.cell_styles = usual.cell_styles;
        }
        let mut names = BTreeSet::new();
        for s in &self.styles {
            if let Some(xf_id) = style_at.get(&s.xf) {
                if names.insert(s.style.name.to_lowercase()) {
                    out.cell_styles.push(CellStyle {
                        xf_id: *xf_id,
                        ..s.style.clone()
                    });
                }
            }
        }
        out.num_fmts = number_formats(&out, formats);
        if out.cell_xfs.is_empty() {
            out = Stylesheet::default_styles();
        }
        Look {
            styles: out,
            cells,
            fonts,
            theme: theme_part(&self.theme),
            palette: self.palette,
            active: self.active,
        }
    }
}

/// The formats in use that are not the ones every workbook has.
pub(crate) fn number_formats(s: &Stylesheet, formats: &HashMap<u16, String>) -> Vec<NumFmt> {
    let used: BTreeSet<u32> = (s.cell_xfs.iter().chain(&s.cell_style_xfs))
        .map(|x| x.num_fmt_id)
        .collect();
    used.into_iter()
        .filter_map(|id| {
            let small = u16::try_from(id).ok()?;
            let code = formats.get(&small)?;
            let usual = id < 164 && builtin_format(small) == Some(code.as_str());
            (id != 0 && !usual).then(|| NumFmt {
                id,
                code: code.clone(),
            })
        })
        .collect()
}

/// `theme/theme/theme1.xml` of the package in a Theme record.
fn theme_part(package: &[u8]) -> Option<Vec<u8>> {
    if package.is_empty() {
        return None;
    }
    let pkg = bo_opc::Package::read(package, &bo_opc::Limits::default()).ok()?;
    let part = (pkg.parts().iter()).find(|p| p.name.ends_with("/theme1.xml"))?;
    Some(part.data.clone())
}

/// The cells of a Ref8U: first and last row, first and last column.
pub(crate) fn ref8(d: &[u8], off: usize) -> Result<CellRange> {
    let (r1, r2) = (u16_at(d, off)?, u16_at(d, off + 2)?);
    let (c1, c2) = (u16_at(d, off + 4)?, u16_at(d, off + 6)?);
    let col = |c: u16| u32::from(c).min(COLS - 1);
    Ok(CellRange::new(
        CellRef::new(r1.into(), col(c1)),
        CellRef::new(r2.into(), col(c2)),
    ))
}

/// Reads the frame of the sheet whose substream begins at `pos`: all but cells and notes.
/// A damaged record is passed over.
pub(crate) fn read_frame(
    stream: &[u8],
    pos: usize,
    look: &Look,
    ctx: &FormulaCtx,
    dxfs: &mut Vec<Dxf>,
) -> (Worksheet, Option<XlsFilter>, BTreeSet<Lost>) {
    let mut ws = Worksheet::default();
    let mut lost = BTreeSet::new();
    let mut view = SheetView::default();
    let mut frame = Frame::default();
    let mut rules = XlsRules::new(ctx, dxfs, &look.palette);
    let mut guard = SheetProtection::default();
    let mut depth = 0usize;
    for rec in records(stream, pos) {
        let d = rec.data;
        // A rule that cannot be read is told, not passed over.
        let rule = match rec.typ {
            BOF => {
                depth += 1;
                continue;
            }
            EOF if depth <= 1 => break,
            EOF => {
                depth -= 1;
                continue;
            }
            _ if depth != 1 => continue,
            COND_FMT => rules.begin(d, 0),
            COND_FMT12 => rules.begin(d, 12),
            CF => rules.cf(d),
            CF12 => rules.cf12(d),
            CF_EX => rules.cf_ex(d),
            DV => {
                if rules.validation(d).is_err() {
                    lost.insert(Lost::Validation);
                }
                continue;
            }
            _ => {
                let _ = guard.xls(rec.typ, d);
                if (frame.tables).record(rec.typ, d, ctx, rules.dxfs, &look.palette) {
                    continue;
                }
                frame.filter.record(rec.typ, d, rules.dxfs, &look.palette);
                let _ = frame.record(rec, look, &mut ws, &mut view, &mut lost);
                continue;
            }
        };
        if rule.is_err() {
            lost.insert(Lost::ConditionalFormats);
        }
    }
    let incomplete;
    (ws.conditional_formats, ws.data_validations, incomplete) = rules.finish();
    if incomplete {
        lost.insert(Lost::ConditionalFormats);
    }
    ws.tables = frame.tables.finish(ctx, dxfs, &look.palette);
    if frame.tables.incomplete {
        lost.insert(Lost::Tables);
    }
    if guard.ranges {
        lost.insert(Lost::Protection);
    }
    ws.unknown.extend(guard.finish());
    if frame.combo && !frame.filtered && !has_list(&ws) {
        lost.insert(Lost::Controls);
    }
    let filter = frame.filtered.then(|| std::mem::take(&mut frame.filter));
    frame.finish(&mut ws, view);
    (ws, filter, lost)
}

/// What is known only when the whole sheet has been read.
#[derive(Debug, Default)]
struct Frame {
    default_height: u16,
    frozen: Option<PaneState>,
    margins: [Option<f64>; 6],
    fit: Option<(u32, u32)>,
    rows: BTreeMap<u32, (RowInfo, u16)>,
    /// There is an arrow button: of a filter, of a list of values, or a control.
    combo: bool,
    /// The sheet has filter arrows.
    filtered: bool,
    filter: XlsFilter,
    tables: Tables,
}

/// The arrow button can be that of a list of values.
fn has_list(ws: &Worksheet) -> bool {
    let mut rules = ws.data_validations.iter();
    rules.any(|v| v.kind.as_deref() == Some("list"))
}

impl Frame {
    fn record(
        &mut self,
        rec: Rec<'_>,
        look: &Look,
        ws: &mut Worksheet,
        view: &mut SheetView,
        lost: &mut BTreeSet<Lost>,
    ) -> Result<()> {
        let d = rec.data;
        let p = &mut ws.page_setup;
        let on = || u16_at(d, 0).map(|v| v == 1);
        match rec.typ {
            ROW => self.row(d, look)?,
            COL_INFO => {
                let (first, last) = (u32::from(u16_at(d, 0)?), u32::from(u16_at(d, 2)?));
                let last = last.min(COLS - 1);
                let flags = u16_at(d, 8)?;
                if first <= last && ws.cols.len() < COLS as usize {
                    ws.cols.push(col_info(
                        (first, last),
                        u32::from(u16_at(d, 4)?),
                        look.style(u16_at(d, 6)?),
                        flags,
                    ));
                }
            }
            DEF_COL_WIDTH => {
                ws.format.base_col_width = Some(u16_at(d, 0)?.into()).filter(|w| *w != 8);
            }
            STANDARD_WIDTH => {
                ws.format.default_col_width = Some(f64::from(u16_at(d, 0)?) / 256.0);
            }
            DEFAULT_ROW_HEIGHT => {
                let flags = u16_at(d, 0)?;
                self.default_height = u16_at(d, 2)?;
                ws.format.default_row_height = twips(self.default_height);
                ws.format.custom_height = flags & 1 != 0;
                ws.format.zero_height = flags & 2 != 0;
            }
            MERGE_CELLS => {
                for k in 0..usize::from(u16_at(d, 0)?) {
                    let range = ref8(d, 2 + 8 * k)?;
                    if range.first != range.last && ws.merges.len() < 65_536 {
                        ws.merges.push(range);
                    }
                }
            }
            WS_BOOL => {
                let flags = u16_at(d, 0)?;
                ws.props.summary_below = (flags & 0x40 == 0).then_some(false);
                ws.props.summary_right = (flags & 0x80 == 0).then_some(false);
                ws.props.fit_to_page = (flags & 0x100 != 0).then_some(true);
            }
            SHEET_EXT => {
                let color = if u32_at(d, 12)? >= 40 {
                    let value = slice(d, 28, 4)?;
                    let mut c = match u32_at(d, 24)? {
                        1 => indexed(u32_at(value, 0)?),
                        2 => rgb(value[0], value[1], value[2]),
                        3 => SheetColor {
                            theme: u32_at(value, 0).ok().filter(|t| *t < 12),
                            ..SheetColor::default()
                        },
                        _ => return Ok(()),
                    };
                    let shade = f64_at(d, 32)?;
                    c.tint = Some(shade).filter(|t| *t != 0.0 && t.abs() <= 1.0);
                    c
                } else {
                    let icv = u32_at(d, 16)? & 0x7F;
                    if icv == 0x7F {
                        return Ok(());
                    }
                    indexed(icv)
                };
                ws.props.tab_color = Some(from_palette(color, &look.palette));
            }
            WINDOW2 => {
                let flags = u16_at(d, 0)?;
                let off = |bit: u16| (flags & bit == 0).then_some(false);
                view.show_grid_lines = off(0x02);
                view.show_headers = off(0x04);
                view.right_to_left = flags & 0x40 != 0;
                view.tab_selected = flags & 0x200 != 0;
                view.top_left_cell = corner(u16_at(d, 2)?.into(), u16_at(d, 4)?.into());
                let mut say = |yes: bool, name: &str, value: &str| {
                    if yes {
                        view.attrs.push((name.into(), value.into()));
                    }
                };
                say(flags & 0x01 != 0, "showFormulas", "1");
                say(flags & 0x10 == 0, "showZeros", "0");
                say(flags & 0x80 == 0, "showOutlineSymbols", "0");
                say(flags & 0x800 != 0, "view", "pageBreakPreview");
                self.frozen = (flags & 0x08 != 0).then_some(if flags & 0x100 != 0 {
                    PaneState::Frozen
                } else {
                    PaneState::FrozenSplit
                });
            }
            // The page layout view: fPageLayoutView is the first bit of the flags.
            PLV if u16_at(d, 14)? & 1 != 0 => {
                view.attrs.retain(|(name, _)| name != "view");
                view.attrs.push(("view".into(), "pageLayout".into()));
            }
            SCL => {
                let (n, of) = (u32::from(u16_at(d, 0)?), u32::from(u16_at(d, 2)?));
                let zoom = (n * 100 + of / 2).checked_div(of);
                view.zoom_scale = zoom.filter(|z| (10..=400).contains(z) && *z != 100);
            }
            PANE => {
                let at = |k: usize| u16_at(d, 2 * k);
                view.pane = pane(
                    (at(0)?.into(), at(1)?.into()),
                    (at(2)?.into(), at(3)?.into()),
                    u32::from(u8_at(d, 8)?),
                    self.frozen.unwrap_or(PaneState::Split),
                );
            }
            SELECTION => {
                let n = usize::from(u16_at(d, 7)?).min(1000);
                let list: Vec<String> = (0..n)
                    .map_while(|k| {
                        let at = 9 + 6 * k;
                        let row = |o| u16_at(d, at + o).ok().map(u32::from);
                        let col = |o| u8_at(d, at + o).ok().map(u32::from);
                        let (r1, r2, c1, c2) = (row(0)?, row(2)?, col(4)?, col(5)?);
                        let range = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2));
                        Some(range.to_string())
                    })
                    .collect();
                let active = (u16_at(d, 1)?.into(), u16_at(d, 3)?.into());
                select(view, u8_at(d, 0)?.into(), active, &list.join(" "));
            }
            HLINK => {
                if ws.hyperlinks.len() < 65_536 {
                    ws.hyperlinks.push(hyperlink(d)?);
                }
            }
            HLINK_TOOLTIP => {
                let range = ref8(d, 2)?;
                let text = utf16(d.get(10..).unwrap_or_default());
                if let Some(h) = ws
                    .hyperlinks
                    .iter_mut()
                    .rev()
                    .take(16)
                    .find(|h| h.range == range)
                {
                    h.tooltip = Some(until_nul(&text).to_owned());
                }
            }
            HEADER | FOOTER => {
                let text = xl_unicode_string(d, 0).map(|s| s.0).ok();
                let text = text.filter(|t| !t.is_empty());
                if rec.typ == HEADER {
                    p.odd_header = text;
                } else {
                    p.odd_footer = text;
                }
            }
            HEADER_FOOTER => header_footer(d, p)?,
            H_CENTER => p.horizontal_centered = on()?,
            V_CENTER => p.vertical_centered = on()?,
            PRINT_ROW_COL => p.print_headings = on()?,
            PRINT_GRID => p.print_grid_lines = on()?,
            LEFT_MARGIN | RIGHT_MARGIN | TOP_MARGIN | BOTTOM_MARGIN => {
                self.margins[usize::from(rec.typ - LEFT_MARGIN)] = Some(f64_at(d, 0)?);
            }
            SETUP => {
                let at = |k: usize| u16_at(d, 2 * k).map(u32::from);
                let flags = at(5)?;
                self.margins[4] = Some(f64_at(d, 16)?);
                self.margins[5] = Some(f64_at(d, 24)?);
                self.fit = Some((at(3)?, at(4)?));
                // fNoPls: the paper, the scale and the orientation were never set.
                let set = flags & 0x04 == 0;
                let page = PageNumbers {
                    paper: at(0)?,
                    scale: at(1)?,
                    first: i32::from(i16_at(d, 4)?),
                    set,
                    landscape: flags & 0x02 == 0 && flags & 0x40 == 0,
                    over_then_down: flags & 0x01 != 0,
                    black_and_white: flags & 0x08 != 0,
                    draft: flags & 0x10 != 0,
                    comments: flags & 0x20 != 0,
                    comments_at_end: flags & 0x200 != 0,
                    use_first: flags & 0x80 != 0,
                    oriented: flags & 0x40 == 0,
                };
                page.write(p);
            }
            HORIZONTAL_BREAKS | VERTICAL_BREAKS => {
                let breaks: Vec<u32> = (0..usize::from(u16_at(d, 0)?))
                    .map_while(|k| u16_at(d, 2 + 6 * k).ok())
                    // The number is that of the first row or column of the next page.
                    .filter_map(|v| u32::from(v).checked_sub(1))
                    .collect();
                if rec.typ == HORIZONTAL_BREAKS {
                    p.row_breaks = breaks;
                } else {
                    p.col_breaks = breaks;
                }
            }
            SX_VIEW => {
                lost.insert(Lost::PivotTables);
            }
            AUTO_FILTER_INFO => self.filtered = true,
            // §2.5.143 FtCmo: the kind of object after the first four bytes.
            OBJ if u16_at(d, 0)? == 0x15 => match u16_at(d, 4)? {
                0x14 => self.combo = true,
                0x07 | 0x0B..=0x13 => {
                    lost.insert(Lost::Controls);
                }
                // Charts, pictures and shapes: see `xls_draw`.
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }

    /// §2.4.221 Row.
    fn row(&mut self, d: &[u8], look: &Look) -> Result<()> {
        let height = u16_at(d, 6)?;
        let flags = u16_at(d, 12)?;
        let more = u16_at(d, 14)?;
        let style = (flags & 0x80 != 0).then(|| look.style(more & 0x0FFF));
        let info = RowInfo {
            height: None,
            custom_height: flags & 0x40 != 0,
            hidden: flags & 0x20 != 0,
            outline_level: (flags & 7) as u8,
            collapsed: flags & 0x10 != 0,
            style: style.filter(|s| *s != 0),
            thick_top: more & 0x1000 != 0,
            thick_bot: more & 0x2000 != 0,
            attrs: Vec::new(),
        };
        self.rows.insert(u16_at(d, 0)?.into(), (info, height));
        Ok(())
    }

    fn finish(self, ws: &mut Worksheet, view: SheetView) {
        for (r, (mut info, height)) in self.rows {
            // The highest bit: the row has the default height.
            if height & 0x8000 == 0 && (info.custom_height || height != self.default_height) {
                info.height = twips(height);
            }
            if info != RowInfo::default() {
                ws.rows.insert(r, info);
            }
        }
        settle_columns(ws);
        let m = self.margins;
        if m.iter().any(Option::is_some) {
            ws.page_setup.margins = Some(margins(m));
        }
        if let Some((wide, tall)) = self.fit {
            fit(&mut ws.page_setup, wide, tall);
        }
        ws.views = vec![view];
        settle_page(ws);
    }
}

fn indexed(i: u32) -> SheetColor {
    SheetColor {
        indexed: Some(i),
        ..SheetColor::default()
    }
}

/// What both formats say of a range of columns; `width` in 1/256 of a character.
pub(crate) fn col_info((min, max): (u32, u32), width: u32, style: u32, flags: u16) -> ColInfo {
    let width = f64::from(width) / 256.0;
    ColInfo {
        min,
        max,
        width: (width <= 255.0).then_some(width),
        hidden: flags & 0x01 != 0,
        custom_width: flags & 0x02 != 0,
        best_fit: flags & 0x04 != 0,
        outline_level: (flags >> 8 & 7) as u8,
        collapsed: flags & 0x1000 != 0,
        style: (style != 0).then_some(style),
    }
}

/// Columns in order and without overlaps, and the deepest outline levels.
pub(crate) fn settle_columns(ws: &mut Worksheet) {
    ws.cols.sort_by_key(|c| c.min);
    // Columns that only repeat the default width.
    let usual = ws.format.default_col_width;
    ws.cols.retain(|c| {
        let plain = ColInfo {
            min: c.min,
            max: c.max,
            width: usual,
            ..ColInfo::default()
        };
        usual.is_none() || *c != plain
    });
    let mut next = 0;
    ws.cols.retain(|c| {
        let free = c.min >= next && c.min <= c.max;
        if free {
            next = c.max + 1;
        }
        free
    });
    let deepest = |levels: &mut dyn Iterator<Item = u8>| levels.max().unwrap_or(0);
    ws.format.outline_level_col = deepest(&mut ws.cols.iter().map(|c| c.outline_level));
    ws.format.outline_level_row = deepest(&mut ws.rows.values().map(|r| r.outline_level));
}

/// Marks which elements the page setup needs.
pub(crate) fn settle_page(ws: &mut Worksheet) {
    let p = &mut ws.page_setup;
    p.has_print_options =
        p.print_grid_lines || p.print_headings || p.horizontal_centered || p.vertical_centered;
    if ws.props.fit_to_page.is_none() && p.scale.is_some() {
        p.fit_to_width = None;
        p.fit_to_height = None;
    }
    p.has_page_setup = p.paper_size.is_some()
        || p.orientation.is_some()
        || p.scale.is_some()
        || p.fit_to_width.is_some()
        || p.fit_to_height.is_some()
        || !p.attrs.is_empty();
    let props = &mut ws.props;
    props.present = props.tab_color.is_some()
        || props.summary_below.is_some()
        || props.summary_right.is_some()
        || props.fit_to_page.is_some();
}

/// Left, right, top, bottom, header, footer; the usual ones where the file has none.
pub(crate) fn margins(m: [Option<f64>; 6]) -> PageMargins {
    let usual = [0.75, 0.75, 1.0, 1.0, 0.5, 0.5];
    let at = |k: usize| {
        m[k].filter(|v| v.is_finite() && (0.0..49.0).contains(v))
            .unwrap_or(usual[k])
    };
    PageMargins {
        left: at(0),
        right: at(1),
        top: at(2),
        bottom: at(3),
        header: at(4),
        footer: at(5),
    }
}

/// Pages wide and tall; 0 is as many as needed.
pub(crate) fn fit(p: &mut PageSetup, wide: u32, tall: u32) {
    let kept = |v: u32| (v != 1 && v <= 32_767).then_some(v);
    p.fit_to_width = kept(wide);
    p.fit_to_height = kept(tall);
}

/// The page setup both formats have.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PageNumbers {
    pub paper: u32,
    pub scale: u32,
    pub first: i32,
    pub set: bool,
    pub oriented: bool,
    pub landscape: bool,
    pub over_then_down: bool,
    pub black_and_white: bool,
    pub draft: bool,
    pub comments: bool,
    pub comments_at_end: bool,
    pub use_first: bool,
}

impl PageNumbers {
    pub fn write(self, p: &mut PageSetup) {
        if self.set {
            p.paper_size = Some(self.paper).filter(|v| *v > 1);
            p.scale = Some(self.scale).filter(|s| (10..=400).contains(s) && *s != 100);
            if self.oriented {
                p.orientation = Some(
                    if self.landscape {
                        "landscape"
                    } else {
                        "portrait"
                    }
                    .into(),
                );
            }
        }
        let mut say = |yes: bool, name: &str, value: String| {
            if yes {
                p.attrs.push((name.into(), value));
            }
        };
        let first = self.use_first;
        say(
            first && self.first != 1,
            "firstPageNumber",
            self.first.to_string(),
        );
        say(self.over_then_down, "pageOrder", "overThenDown".into());
        say(self.black_and_white, "blackAndWhite", "1".into());
        say(self.draft, "draft", "1".into());
        let place = if self.comments_at_end {
            "atEnd"
        } else {
            "asDisplayed"
        };
        say(self.comments, "cellComments", place.into());
        say(first, "useFirstPageNumber", "1".into());
    }
}

/// The flags of `headerFooter` (§18.3.1.46), the same in both formats.
pub(crate) fn header_footer_flags(p: &mut PageSetup, flags: u16) {
    p.different_odd_even = flags & 1 != 0;
    p.different_first = flags & 2 != 0;
    for (bit, name) in [(4, "scaleWithDoc"), (8, "alignWithMargins")] {
        if flags & bit == 0 {
            p.header_footer_attrs.push((name.into(), "0".into()));
        }
    }
}

/// HeaderFooter: the texts of even and first pages.
fn header_footer(d: &[u8], p: &mut PageSetup) -> Result<()> {
    // The one of a custom view names it.
    if slice(d, 12, 16)?.iter().any(|b| *b != 0) {
        return Ok(());
    }
    header_footer_flags(p, u16_at(d, 28)?);
    let mut at = 38;
    let mut texts = [None, None, None, None];
    for (k, text) in texts.iter_mut().enumerate() {
        if u16_at(d, 30 + 2 * k)? > 0 {
            let (s, used) = xl_unicode_string(d, at)?;
            at += used;
            *text = Some(s);
        }
    }
    [p.even_header, p.even_footer, p.first_header, p.first_footer] = texts;
    Ok(())
}

fn until_nul(s: &str) -> &str {
    s.split('\0').next().unwrap_or_default()
}

/// §2.4.140 HLink: the cells, then a hyperlink object ([MS-OSHARED]).
fn hyperlink(d: &[u8]) -> Result<Hyperlink> {
    const URL: [u8; 4] = [0xE0, 0xC9, 0xEA, 0x79];
    const FILE: [u8; 4] = [0x03, 0x03, 0x00, 0x00];
    let range = ref8(d, 0)?;
    // Eight bytes of cells, a class id, the version.
    let flags = u32_at(d, 28)?;
    let mut at = 32;
    let string = |at: &mut usize| -> Result<String> {
        let bytes = (u32_at(d, *at)? as usize).saturating_mul(2);
        let text = utf16(slice(d, *at + 4, bytes)?);
        *at += 4 + bytes;
        Ok(until_nul(&text).to_owned())
    };
    let display = (flags & 0x10 != 0).then(|| string(&mut at)).transpose()?;
    if flags & 0x80 != 0 {
        string(&mut at)?;
    }
    let mut target = None;
    if flags & 0x01 != 0 {
        if flags & 0x100 != 0 {
            target = Some(string(&mut at)?);
        } else {
            let class = slice(d, at, 16)?;
            at += 16;
            if class[..4] == URL {
                let len = u32_at(d, at)? as usize;
                target = Some(until_nul(&utf16(slice(d, at + 4, len)?)).to_owned());
                at += 4 + len;
            } else if class[..4] == FILE {
                let up = usize::from(u16_at(d, at)?).min(64);
                let len = u32_at(d, at + 2)? as usize;
                let mut path = until_nul(&latin1(slice(d, at + 6, len)?)).to_owned();
                // Two ends, five reserved numbers, then the path again as Unicode.
                at = at.saturating_add(6 + len + 24);
                let more = u32_at(d, at)? as usize;
                if more >= 6 {
                    let len = u32_at(d, at + 4)? as usize;
                    path = utf16(slice(d, at + 10, len)?);
                }
                at = at.saturating_add(4 + more);
                let web = path.contains("://") || path.starts_with("mailto:");
                let rooted = path.starts_with("\\\\") || path.get(1..2) == Some(":");
                target = Some(if web || !rooted {
                    format!("{}{path}", "..\\".repeat(up))
                } else {
                    format!("file:///{path}")
                });
            }
        }
    }
    let location = (flags & 0x08 != 0).then(|| string(&mut at)).transpose()?;
    Ok(Hyperlink {
        range,
        target: target.filter(|t| !t.is_empty()),
        location: location.filter(|t| !t.is_empty()),
        display: display.filter(|t| !t.is_empty()),
        tooltip: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §18.8.10 `xf@xfId` of every cell format names a format of `cellStyleXfs`, also when the
    /// file has XF records of cells only.
    #[test]
    fn cell_formats_have_a_style_format() {
        let xf = [0u8; 20];
        let mut raw = RawLook::default();
        raw.record(Rec { typ: XF, data: &xf });
        let s = raw.build(&HashMap::new()).styles;
        assert_eq!((s.cell_xfs.len(), s.cell_style_xfs.len()), (1, 1));
        assert_eq!(s.cell_xfs[0].xf_id, Some(0));
        assert_eq!(s.cell_styles[0].name, "Normal");
    }

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            let mut raw = RawLook::default();
            for typ in [FONT, XF, XF_EXT, PALETTE, STYLE, STYLE_EXT, THEME, CONTINUE, WINDOW1] {
                raw.record(Rec { typ, data: &data });
            }
            let look = raw.build(&HashMap::new());
            for typ in 0..0x0900u16 {
                let mut ws = Worksheet::default();
                let mut view = SheetView::default();
                let mut frame = Frame::default();
                let _ = frame.record(Rec { typ, data: &data }, &look, &mut ws, &mut view, &mut BTreeSet::new());
                frame.finish(&mut ws, view);
            }
        }
    }
}
