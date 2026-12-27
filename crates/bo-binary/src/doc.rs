//! Word 97–2003 binary documents ([MS-DOC]).
//!
//! Pipeline: FIB (§2.5) → table stream → CLX / piece table (§2.9.38, §2.9.177)
//! → character positions mapped to file offsets → CHPX / PAPX through the bin
//! tables and FKPs (§2.9.31, §2.9.33, §2.9.166, §2.9.167) → stylesheet
//! (§2.9.271 STSH) and font table (§2.9.272 SttbfFfn) → sections (§2.9.255
//! PlcfSed, §2.9.252 Sepx).

use crate::bytes::{i16_at, i32_at, slice, u16_at, u32_at, u8_at};
use crate::doc_fields::is_mark;
use crate::doc_lists::{beside_level, Lists};
use crate::doc_lost::{self, DocLost};
use crate::doc_review::{before_wall, prop_mark, Marks, Who};
use crate::doc_section::sections;
use crate::doc_table::RowLook;
use crate::{malformed, BinaryError, Cfb, Result};
use bo_model::{
    Alignment, Color, Document, HalfPoints, LineSpacing, ParaProps, ParaPropsChange, Paragraph,
    Run, RunContent, RunProps, Section, Twips, Underline,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Options for [`read_doc_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocOptions {
    /// Convert runs in TCVN3 (`.Vn*`) / VNI (`VNI-*`) fonts to Unicode (prompt §2).
    pub convert_legacy_vietnamese: bool,
}

impl Default for DocOptions {
    fn default() -> Self {
        DocOptions {
            convert_legacy_vietnamese: true,
        }
    }
}

/// Maximum number of characters read from the main document.
const MAX_CHARS: u32 = 64 * 1024 * 1024;
/// Maximum depth of style inheritance.
const MAX_STYLE_DEPTH: usize = 16;
/// §2.9.255 istd value meaning "no base style".
const ISTD_NIL: u16 = 0x0FFF;

/// Read a `.doc` file with default options.
pub fn read_doc(bytes: &[u8]) -> Result<Document> {
    read_doc_with(bytes, &DocOptions::default())
}

/// Read a `.doc` file.
pub fn read_doc_with(bytes: &[u8], opts: &DocOptions) -> Result<Document> {
    read(bytes, opts).map(|r| r.0)
}

/// Read a `.doc` file, with what it has and the document has not.
pub fn read_doc_lost(bytes: &[u8]) -> Result<(Document, BTreeSet<DocLost>)> {
    read(bytes, &DocOptions::default())
}

fn read(bytes: &[u8], opts: &DocOptions) -> Result<(Document, BTreeSet<DocLost>)> {
    let mut cfb = Cfb::open(bytes)?;
    let word = cfb.read("/WordDocument")?;
    let mut fib = Fib::parse(&word)?;
    let table_name = if fib.which_table {
        "/1Table"
    } else {
        "/0Table"
    };
    let table = if cfb.has(table_name) {
        cfb.read(table_name)?
    } else {
        return Err(BinaryError::Missing(table_name.into()));
    };
    // §2.3.3 Data stream
    let data = if cfb.has("/Data") {
        cfb.read("/Data").unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut reader = Reader::new(&word, &table, data, &fib)?;
    let mut lost = doc_lost::find(&fib);
    let mut doc = reader.document();
    lost.append(&mut reader.unread);
    if opts.convert_legacy_vietnamese {
        bo_encoding::convert_document(&mut doc);
    }
    Ok((doc, lost))
}

// ---------------------------------------------------------------------------
// FIB (§2.5.1)
// ---------------------------------------------------------------------------

/// Lengths of the stories after the main document (§2.5.5 FibRgLw97), in characters.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Stories {
    pub footnotes: u32,
    pub headers: u32,
    pub comments: u32,
    pub endnotes: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Fib {
    which_table: bool,
    pub ccp_text: u32,
    /// Characters of all stories.
    pub ccp_all: u32,
    pub ccp: Stories,
    /// fibRgFcLcb97 pairs.
    pub fc_lcb: Vec<(u32, u32)>,
}

/// Indices into FibRgFcLcb97 (§2.5.6).
pub(crate) mod fcl {
    pub const STSHF: usize = 1;
    pub const PLCFFND_REF: usize = 2;
    pub const PLCFFND_TXT: usize = 3;
    pub const PLCFAND_REF: usize = 4;
    pub const PLCFAND_TXT: usize = 5;
    pub const PLCF_SED: usize = 6;
    pub const PLCF_HDD: usize = 11;
    pub const PLCF_BTE_CHPX: usize = 12;
    pub const PLCF_BTE_PAPX: usize = 13;
    pub const STTBF_FFN: usize = 15;
    pub const PLCF_FLD_MOM: usize = 16;
    pub const PLCF_FLD_HDR: usize = 17;
    pub const PLCF_FLD_FTN: usize = 18;
    pub const STTBF_BKMK: usize = 21;
    pub const PLCF_BKF: usize = 22;
    pub const PLCF_BKL: usize = 23;
    pub const CLX: usize = 33;
    /// Document settings (§2.7.1 Dop).
    pub const DOP: usize = 31;
    pub const GRP_XST_ATN_OWNERS: usize = 36;
    pub const STTBF_ATN_BKMK: usize = 37;
    pub const PLC_SPA_MOM: usize = 40;
    pub const PLC_SPA_HDR: usize = 41;
    pub const PLCF_ATN_BKF: usize = 42;
    pub const PLCF_ATN_BKL: usize = 43;
    pub const PLCFEND_REF: usize = 46;
    pub const PLCFEND_TXT: usize = 47;
    pub const PLCF_FLD_EDN: usize = 48;
    pub const STTBF_RMARK: usize = 51;
    pub const PLF_LST: usize = 73;
    pub const PLF_LFO: usize = 74;
    /// Of FibRgFcLcb2002 (§2.5.8), after 93 and 15 pairs.
    pub const ATRD_EXTRA: usize = 112;
}

impl Fib {
    fn parse(w: &[u8]) -> Result<Fib> {
        // §2.5.2 FibBase
        if u16_at(w, 0)? != 0xA5EC {
            return Err(malformed("WordDocument: bad wIdent"));
        }
        let flags = u16_at(w, 0x0A)?;
        if flags & 0x0100 != 0 {
            // fEncrypted
            return Err(BinaryError::Encrypted);
        }
        let which_table = flags & 0x0200 != 0;
        // §2.5.1: csw, fibRgW, cslw, fibRgLw, cbRgFcLcb, fibRgFcLcbBlob
        let csw = u16_at(w, 32)? as usize;
        let lw_off = 34 + csw * 2;
        let cslw = u16_at(w, lw_off)? as usize;
        let rglw = lw_off + 2;
        // §2.5.5 FibRgLw97: ccpText is the 4th 32-bit value.
        let ccp_text = u32_at(w, rglw + 12)?;
        let ccp = |i: usize| u32_at(w, rglw + 4 * i).unwrap_or(0);
        let fc_off = rglw + cslw * 4;
        let cb = u16_at(w, fc_off)? as usize;
        let base = fc_off + 2;
        let mut fc_lcb = Vec::with_capacity(cb);
        for i in 0..cb.min(256) {
            let fc = u32_at(w, base + i * 8)?;
            let lcb = u32_at(w, base + i * 8 + 4)?;
            fc_lcb.push((fc, lcb));
        }
        Ok(Fib {
            which_table,
            ccp_text: ccp_text.min(MAX_CHARS),
            // ccpText, ccpFtn, ccpHdd, (reserved), ccpAtn, ccpEdn, ccpTxbx, ccpHdrTxbx and one
            // paragraph mark more when there is one of the others.
            ccp_all: ([3, 4, 5, 7, 8, 9, 10].iter())
                .fold(1u32, |n, i| n.saturating_add(ccp(*i)))
                .min(MAX_CHARS),
            ccp: Stories {
                footnotes: ccp(4),
                headers: ccp(5),
                comments: ccp(7),
                endnotes: ccp(8),
            },
            fc_lcb,
        })
    }

    /// Slice of the table stream for FibRgFcLcb entry `i` (empty if absent).
    fn table_slice<'t>(&self, table: &'t [u8], i: usize) -> Result<&'t [u8]> {
        match self.fc_lcb.get(i) {
            Some(&(fc, lcb)) if lcb > 0 => slice(table, fc as usize, lcb as usize),
            _ => Ok(&[]),
        }
    }
}

// ---------------------------------------------------------------------------
// Sprm handling (§2.6)
// ---------------------------------------------------------------------------

/// Iterate (sprm, operand) pairs of a grpprl.
pub(crate) fn sprms(grpprl: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 <= grpprl.len() {
        let sprm = u16::from_le_bytes([grpprl[i], grpprl[i + 1]]);
        i += 2;
        // §2.2.5.1 Sprm.spra → operand size
        let size = match sprm >> 13 {
            0 | 1 => 1,
            2 | 4 | 5 => 2,
            3 => 4,
            7 => 3,
            _ => {
                // spra 6: variable length
                if sprm == 0xD608 || sprm == 0xD606 {
                    // sprmTDefTable: 2-byte cb = remaining size + 1
                    let Ok(cb) = u16_at(grpprl, i) else { break };
                    2 + (cb as usize).saturating_sub(1)
                } else if sprm == 0xC615 {
                    // sprmPChgTabs: cb 255 means a complex layout; give up on the rest.
                    let Ok(cb) = u8_at(grpprl, i) else { break };
                    if cb == 255 {
                        break;
                    }
                    1 + cb as usize
                } else {
                    let Ok(cb) = u8_at(grpprl, i) else { break };
                    1 + cb as usize
                }
            }
        };
        let Some(op) = grpprl.get(i..i + size) else {
            break;
        };
        out.push((sprm, op));
        i += size;
    }
    out
}

/// §2.9.119 Ico → RGB.
pub(crate) fn ico_color(ico: u8) -> Option<Color> {
    let (r, g, b) = match ico {
        1 => (0, 0, 0),
        2 => (0, 0, 255),
        3 => (0, 255, 255),
        4 => (0, 255, 0),
        5 => (255, 0, 255),
        6 => (255, 0, 0),
        7 => (255, 255, 0),
        8 => (255, 255, 255),
        9 => (0, 0, 128),
        10 => (0, 128, 128),
        11 => (0, 128, 0),
        12 => (128, 0, 128),
        13 => (128, 0, 0),
        14 => (128, 128, 0),
        15 => (128, 128, 128),
        16 => (192, 192, 192),
        _ => return None,
    };
    Some(Color { r, g, b })
}

/// Character properties being accumulated.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Chp {
    pub props: RunProps,
    pub istd: Option<u16>,
    /// Where in the Data stream the picture or the data of the character is, and which it is.
    pub place: Option<u32>,
    pub data: bool,
}

/// §2.6.1 toggle operand: 0 off, 1 on, 0x80 = style value, 0x81 = negated style value.
fn toggle(op: u8, style: Option<bool>) -> Option<bool> {
    match op {
        0 => Some(false),
        1 => Some(true),
        0x80 => style,
        0x81 => Some(!style.unwrap_or(false)),
        _ => None,
    }
}

pub(crate) fn apply_chp(grpprl: &[u8], chp: &mut Chp, style: &RunProps, fonts: &[String]) {
    for (sprm, op) in sprms(grpprl) {
        let b0 = op.first().copied().unwrap_or(0);
        let w = || u16_at(op, 0).ok();
        match sprm {
            // sprmCFBold, sprmCFItalic, sprmCFStrike, sprmCFDStrike
            0x0835 => chp.props.bold = toggle(b0, style.bold).or(chp.props.bold),
            0x0836 => chp.props.italic = toggle(b0, style.italic).or(chp.props.italic),
            0x0837 | 0x2A53 => chp.props.strike = toggle(b0, style.strike).or(chp.props.strike),
            // sprmCFVanish (hidden text)
            0x083C => chp.props.hidden = toggle(b0, style.hidden).or(chp.props.hidden),
            // sprmCPicLocation, sprmCFData
            0x6A03 => chp.place = u32_at(op, 0).ok(),
            0x0806 => chp.data = b0 != 0,
            // sprmCKul (§2.9.133 Kul)
            0x2A3E => {
                chp.props.underline = Some(match b0 {
                    0 => Underline::None,
                    3 => Underline::Double,
                    _ => Underline::Single,
                });
            }
            // sprmCHps
            0x4A43 => {
                if let Some(hps) = w().filter(|&h| h > 0) {
                    chp.props.size = Some(HalfPoints(u32::from(hps)));
                }
            }
            // sprmCRgFtc0 (ASCII font), sprmCFtcBi fallback not used
            0x4A4F => {
                if let Some(name) = w().and_then(|f| fonts.get(f as usize)) {
                    chp.props.font = Some(name.clone());
                }
            }
            // sprmCIco
            0x2A42 => chp.props.color = ico_color(b0).or(chp.props.color),
            // sprmCCv (§2.9.43 COLORREF; fAuto = 0xFF)
            0x6870 => {
                if op.len() >= 4 && op[3] != 0xFF {
                    chp.props.color = Some(Color {
                        r: op[0],
                        g: op[1],
                        b: op[2],
                    });
                }
            }
            // sprmCIstd (character style)
            0x4A30 => chp.istd = w(),
            _ => {}
        }
    }
}

/// Paragraph properties being accumulated.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Pap {
    pub props: ParaProps,
    istd: u16,
    /// 1-based LFO index (0 = not in a list).
    ilfo: u16,
    ilvl: u8,
    /// Tables around the paragraph, and the mark it is there.
    in_table: bool,
    itap: u32,
    end: Mark,
}

/// What the mark of a paragraph ends besides it (§2.4.3 Overview of Tables).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Mark {
    #[default]
    Paragraph,
    Cell,
    Row,
}

pub(crate) fn apply_pap(grpprl: &[u8], pap: &mut Pap) {
    for (sprm, op) in sprms(grpprl) {
        let b0 = op.first().copied().unwrap_or(0);
        let s16 = || i16_at(op, 0).ok().map(|v| Twips(i32::from(v)));
        let u16v = || u16_at(op, 0).ok().map(|v| Twips(i32::from(v)));
        match sprm {
            // sprmPIstd
            0x4600 => pap.istd = u16_at(op, 0).unwrap_or(0),
            // sprmPIlfo / sprmPIlvl (§2.6.2)
            0x460B => pap.ilfo = u16_at(op, 0).unwrap_or(0),
            0x260A => pap.ilvl = b0.min(8),
            // sprmPFInTable, sprmPItap, sprmPDtap
            0x2416 => pap.in_table = b0 != 0,
            0x6649 => pap.itap = u32_at(op, 0).unwrap_or(0).min(1000),
            0x664A => {
                let by = i32_at(op, 0).unwrap_or(0).clamp(-1000, 1000);
                pap.itap = pap.itap.saturating_add_signed(by);
            }
            // sprmPFTtp, sprmPFInnerTableCell, sprmPFInnerTtp
            0x2417 | 0x244C if b0 != 0 => pap.end = Mark::Row,
            0x244B if b0 != 0 => pap.end = Mark::Cell,
            // sprmPJc80, sprmPJc (§2.9.132 Jc)
            0x2403 | 0x2461 => {
                pap.props.align = Some(match b0 {
                    1 => Alignment::Center,
                    2 => Alignment::Right,
                    3 | 4 | 5 | 7 | 8 | 9 => Alignment::Justify,
                    _ => Alignment::Left,
                });
            }
            // sprmPDxaLeft80 / sprmPDxaLeft
            0x840F | 0x845E => pap.props.indent_left = s16().or(pap.props.indent_left),
            // sprmPDxaRight80 / sprmPDxaRight
            0x840E | 0x845D => pap.props.indent_right = s16().or(pap.props.indent_right),
            // sprmPDxaLeft180 / sprmPDxaLeft1
            0x8411 | 0x8460 => {
                pap.props.indent_first_line = s16().or(pap.props.indent_first_line);
            }
            // sprmPDyaBefore / sprmPDyaAfter
            0xA413 => pap.props.space_before = u16v().or(pap.props.space_before),
            0xA414 => pap.props.space_after = u16v().or(pap.props.space_after),
            // sprmPDyaLine (§2.9.150 LSPD)
            0x6412 => {
                if let (Ok(dya), Ok(mult)) = (i16_at(op, 0), i16_at(op, 2)) {
                    pap.props.line_spacing = Some(if mult != 0 {
                        LineSpacing::Auto(u32::from(dya.unsigned_abs()))
                    } else if dya < 0 {
                        LineSpacing::Exact(Twips(-i32::from(dya)))
                    } else {
                        LineSpacing::AtLeast(Twips(i32::from(dya)))
                    });
                }
            }
            // sprmPFPageBreakBefore
            0x2407 => pap.props.page_break_before = Some(b0 != 0),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Stylesheet (§2.9.271) and fonts (§2.9.272)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct StyleRaw {
    stk: u8,
    base: u16,
    papx: Vec<u8>,
    chpx: Vec<u8>,
    tapx: Vec<u8>,
}

#[derive(Debug, Default)]
pub(crate) struct Stylesheet {
    styles: Vec<Option<StyleRaw>>,
    default_font: Option<u16>,
    resolved_chp: HashMap<u16, RunProps>,
    resolved_pap: HashMap<u16, ParaProps>,
}

impl Stylesheet {
    fn parse(data: &[u8]) -> Stylesheet {
        Self::try_parse(data).unwrap_or_default()
    }

    fn try_parse(d: &[u8]) -> Result<Stylesheet> {
        let mut out = Stylesheet::default();
        if d.is_empty() {
            return Ok(out);
        }
        let cb_stshi = u16_at(d, 0)? as usize;
        let stshi = slice(d, 2, cb_stshi)?;
        let cstd = u16_at(stshi, 0)? as usize;
        let cb_base = u16_at(stshi, 2)? as usize;
        out.default_font = u16_at(stshi, 12).ok();
        let mut pos = 2 + cb_stshi;
        for _ in 0..cstd.min(4096) {
            let Ok(cb) = u16_at(d, pos) else { break };
            let cb = cb as usize;
            pos += 2;
            if cb == 0 {
                out.styles.push(None);
                continue;
            }
            let Ok(std) = slice(d, pos, cb) else { break };
            pos += cb;
            out.styles.push(Self::parse_std(std, cb_base).ok());
        }
        Ok(out)
    }

    /// §2.9.260 STD.
    fn parse_std(s: &[u8], cb_base: usize) -> Result<StyleRaw> {
        let w2 = u16_at(s, 2)?;
        let stk = (w2 & 0x000F) as u8;
        let base = w2 >> 4;
        let cupx = (u16_at(s, 4)? & 0x000F) as usize;
        // xstzName after StdfBase (+ StdfPost2000)
        let name_off = cb_base;
        let cch = u16_at(s, name_off)? as usize;
        let mut pos = name_off + 2 + cch * 2 + 2;
        let mut upx = Vec::new();
        for _ in 0..cupx {
            let cb = u16_at(s, pos)? as usize;
            pos += 2;
            upx.push(slice(s, pos, cb)?.to_vec());
            pos += cb + (cb & 1);
        }
        let mut raw = StyleRaw {
            stk,
            base,
            ..StyleRaw::default()
        };
        match stk {
            // paragraph style: UpxPapx (istd + grpprl), UpxChpx
            1 => {
                if let Some(p) = upx.first() {
                    raw.papx = p.get(2..).unwrap_or_default().to_vec();
                }
                if let Some(c) = upx.get(1) {
                    raw.chpx.clone_from(c);
                }
            }
            // character style: UpxChpx
            2 => {
                if let Some(c) = upx.first() {
                    raw.chpx.clone_from(c);
                }
            }
            // table style: UpxTapx, UpxPapx, UpxChpx
            3 => raw.tapx = upx.into_iter().next().unwrap_or_default(),
            _ => {}
        }
        Ok(raw)
    }

    /// The table properties of style `istd` and those it is based on.
    fn tapx(&self, istd: u16, look: &mut RowLook, depth: usize) {
        let Some(Some(raw)) = self.styles.get(istd as usize) else {
            return;
        };
        if raw.base != ISTD_NIL && raw.base != istd && depth < MAX_STYLE_DEPTH {
            self.tapx(raw.base, look, depth + 1);
        }
        look.apply(&raw.tapx);
    }

    fn chp(&mut self, istd: u16, fonts: &[String], depth: usize) -> RunProps {
        if let Some(r) = self.resolved_chp.get(&istd) {
            return r.clone();
        }
        let Some(Some(raw)) = self.styles.get(istd as usize).cloned() else {
            return RunProps::default();
        };
        let base = if raw.base != ISTD_NIL && raw.base != istd && depth < MAX_STYLE_DEPTH {
            self.chp(raw.base, fonts, depth + 1)
        } else {
            RunProps::default()
        };
        let mut chp = Chp {
            props: base.clone(),
            ..Chp::default()
        };
        apply_chp(&raw.chpx, &mut chp, &base, fonts);
        self.resolved_chp.insert(istd, chp.props.clone());
        chp.props
    }

    fn pap(&mut self, istd: u16, depth: usize) -> ParaProps {
        if let Some(r) = self.resolved_pap.get(&istd) {
            return r.clone();
        }
        let Some(Some(raw)) = self.styles.get(istd as usize).cloned() else {
            return ParaProps::default();
        };
        let base = if raw.base != ISTD_NIL && raw.base != istd && depth < MAX_STYLE_DEPTH {
            self.pap(raw.base, depth + 1)
        } else {
            ParaProps::default()
        };
        let mut pap = Pap {
            props: base,
            istd,
            ..Pap::default()
        };
        if raw.stk == 1 {
            apply_pap(&raw.papx, &mut pap);
        }
        self.resolved_pap.insert(istd, pap.props.clone());
        pap.props
    }
}

/// §2.9.272 SttbfFfn: font names by index.
fn parse_fonts(d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(first) = u16_at(d, 0) else {
        return out;
    };
    let (count, mut pos) = if first == 0xFFFF {
        (u16_at(d, 2).unwrap_or(0) as usize, 6)
    } else {
        (first as usize, 4)
    };
    for _ in 0..count.min(4096) {
        let Ok(cb) = u8_at(d, pos) else { break };
        let cb = cb as usize;
        let Ok(ffn) = slice(d, pos + 1, cb) else {
            break;
        };
        pos += 1 + cb;
        // §2.9.88 FFN: xszFfn starts at offset 39.
        let name_bytes = ffn.get(39..).unwrap_or_default();
        let units: Vec<u16> = name_bytes
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        out.push(String::from_utf16_lossy(&units));
    }
    out
}

// ---------------------------------------------------------------------------
// Property runs from FKPs
// ---------------------------------------------------------------------------

/// A run of file offsets `[start, end)` sharing one grpprl.
#[derive(Debug, Clone)]
pub(crate) struct PropRun {
    pub start: u32,
    pub end: u32,
    pub grpprl: Vec<u8>,
}

fn fkp_page(word: &[u8], pn: u32) -> Option<&[u8]> {
    let off = (pn as usize).checked_mul(512)?;
    word.get(off..off + 512)
}

/// §2.9.31 PlcBteChpx / §2.9.33 PlcBtePapx: (n+1) FCs then n PnFkp.
fn bte_pages(plc: &[u8]) -> Vec<u32> {
    if plc.len() < 4 {
        return Vec::new();
    }
    let n = (plc.len() - 4) / 8;
    (0..n)
        .filter_map(|i| u32_at(plc, 4 * (n + 1) + 4 * i).ok())
        .map(|pn| pn & 0x003F_FFFF)
        .collect()
}

/// §2.9.166 ChpxFkp.
fn chpx_runs(word: &[u8], plc: &[u8]) -> Vec<PropRun> {
    let mut out = Vec::new();
    for pn in bte_pages(plc) {
        let Some(page) = fkp_page(word, pn) else {
            continue;
        };
        let crun = page[511] as usize;
        if 4 * (crun + 1) + crun > 511 {
            continue;
        }
        for i in 0..crun {
            let (Ok(start), Ok(end)) = (u32_at(page, 4 * i), u32_at(page, 4 * (i + 1))) else {
                continue;
            };
            let b = page[4 * (crun + 1) + i] as usize * 2;
            let grpprl = if b == 0 {
                Vec::new()
            } else {
                let cb = page.get(b).copied().unwrap_or(0) as usize;
                page.get(b + 1..b + 1 + cb).unwrap_or_default().to_vec()
            };
            out.push(PropRun { start, end, grpprl });
        }
    }
    out.sort_by_key(|r| r.start);
    out
}

/// §2.9.167 PapxFkp; returned grpprl starts with the 2-byte istd.
fn papx_runs(word: &[u8], plc: &[u8]) -> Vec<PropRun> {
    let mut out = Vec::new();
    for pn in bte_pages(plc) {
        let Some(page) = fkp_page(word, pn) else {
            continue;
        };
        let cpara = page[511] as usize;
        if 4 * (cpara + 1) + 13 * cpara > 511 {
            continue;
        }
        for i in 0..cpara {
            let (Ok(start), Ok(end)) = (u32_at(page, 4 * i), u32_at(page, 4 * (i + 1))) else {
                continue;
            };
            let o = page[4 * (cpara + 1) + 13 * i] as usize * 2;
            let grpprl = if o == 0 {
                Vec::new()
            } else {
                // §2.9.175 PapxInFkp
                let cb = page.get(o).copied().unwrap_or(0) as usize;
                let (data, len) = if cb != 0 {
                    (o + 1, (2 * cb).saturating_sub(1))
                } else {
                    (o + 2, 2 * page.get(o + 1).copied().unwrap_or(0) as usize)
                };
                page.get(data..data + len).unwrap_or_default().to_vec()
            };
            out.push(PropRun { start, end, grpprl });
        }
    }
    out.sort_by_key(|r| r.start);
    out
}

pub(crate) fn find_run(runs: &[PropRun], fc: u32) -> Option<usize> {
    let idx = runs.partition_point(|r| r.start <= fc);
    let i = idx.checked_sub(1)?;
    (fc < runs[i].end).then_some(i)
}

// ---------------------------------------------------------------------------
// Text assembly
// ---------------------------------------------------------------------------

/// What [`Reader::para_props`] finds.
#[derive(Debug, Clone)]
pub(crate) struct ParaLook {
    pub props: ParaProps,
    pub chp: RunProps,
    /// Tables around the paragraph.
    pub depth: u32,
    pub end: Mark,
    /// The row this mark ends.
    pub row: Option<Box<RowLook>>,
}

pub(crate) struct Reader {
    /// (character, file offset) of the main document and the stories after it.
    pub chars: Vec<(u16, u32)>,
    pub chpx: Vec<PropRun>,
    pub papx: Vec<PropRun>,
    pub fonts: Vec<String>,
    pub styles: Stylesheet,
    pub sections: Vec<(u32, Section)>,
    pub lists: Lists,
    /// The table stream, its parts by [`fcl`] and the lengths of the stories.
    pub table: Vec<u8>,
    pub fc_lcb: Vec<(u32, u32)>,
    pub ccp: Stories,
    /// The Data stream: properties too long for their page, pictures.
    pub data: Vec<u8>,
    /// Characters of the main document.
    pub main: usize,
    /// What stands for a character, and what comes before one, by its position.
    pub marks: HashMap<usize, RunContent>,
    pub before: HashMap<usize, Vec<RunContent>>,
    /// The pictures read so far, by the name of their part.
    pub pictures: BTreeMap<String, Arc<Vec<u8>>>,
    /// What turned out not to be readable.
    pub unread: BTreeSet<DocLost>,
    /// The authors of tracked changes, and the changes met so far with their numbers.
    pub authors: Option<Vec<String>>,
    pub changes: HashMap<Who, i32>,
    /// Where locked fields end.
    pub locked: HashSet<usize>,
}

impl Reader {
    /// Part `i` of the table stream (empty if absent).
    pub(crate) fn part(&self, i: usize) -> &[u8] {
        let (fc, lcb) = self.fc_lcb.get(i).copied().unwrap_or_default();
        slice(&self.table, fc as usize, lcb as usize).unwrap_or_default()
    }

    fn new(word: &[u8], table: &[u8], data: Vec<u8>, fib: &Fib) -> Result<Self> {
        let clx = fib.table_slice(table, fcl::CLX)?;
        let chars = Self::piece_text(word, clx, fib.ccp_all)?;
        let fonts = parse_fonts(fib.table_slice(table, fcl::STTBF_FFN).unwrap_or_default());
        let lists = match fib.fc_lcb.get(fcl::PLF_LST) {
            Some(&(fc, lcb)) if lcb > 0 => Lists::parse(
                table.get(fc as usize..).unwrap_or_default(),
                lcb as usize,
                fib.table_slice(table, fcl::PLF_LFO).unwrap_or_default(),
            ),
            _ => Lists::default(),
        };
        Ok(Reader {
            chars,
            chpx: chpx_runs(
                word,
                fib.table_slice(table, fcl::PLCF_BTE_CHPX)
                    .unwrap_or_default(),
            ),
            papx: papx_runs(
                word,
                fib.table_slice(table, fcl::PLCF_BTE_PAPX)
                    .unwrap_or_default(),
            ),
            styles: Stylesheet::parse(fib.table_slice(table, fcl::STSHF).unwrap_or_default()),
            sections: sections(
                word,
                fib.table_slice(table, fcl::PLCF_SED).unwrap_or_default(),
            ),
            fonts,
            lists,
            table: table.to_vec(),
            fc_lcb: fib.fc_lcb.clone(),
            ccp: fib.ccp,
            data,
            main: fib.ccp_text as usize,
            marks: HashMap::new(),
            before: HashMap::new(),
            pictures: BTreeMap::new(),
            unread: BTreeSet::new(),
            authors: None,
            changes: HashMap::new(),
            locked: HashSet::new(),
        })
    }

    /// §2.9.38 Clx → §2.9.177 PlcPcd → characters with their file offsets.
    fn piece_text(word: &[u8], clx: &[u8], ccp: u32) -> Result<Vec<(u16, u32)>> {
        let mut pos = 0;
        let plc = loop {
            match clx.get(pos) {
                // Prc: clxt 0x01, cbGrpprl, grpprl
                Some(1) => {
                    let cb = i16_at(clx, pos + 1)?.max(0) as usize;
                    pos += 3 + cb;
                }
                // Pcdt: clxt 0x02, lcb, PlcPcd
                Some(2) => {
                    let lcb = u32_at(clx, pos + 1)? as usize;
                    break slice(clx, pos + 5, lcb)?;
                }
                _ => return Err(malformed("CLX without piece table")),
            }
        };
        if plc.len() < 4 {
            return Err(malformed("empty piece table"));
        }
        let n = (plc.len() - 4) / 12;
        let mut chars = Vec::with_capacity(ccp.min(1 << 20) as usize);
        for i in 0..n {
            let cp_start = u32_at(plc, 4 * i)?;
            let cp_end = u32_at(plc, 4 * (i + 1))?;
            if cp_start >= ccp {
                break;
            }
            let cp_end = cp_end.min(ccp);
            if cp_end <= cp_start {
                continue;
            }
            // §2.9.178 Pcd: fc is FcCompressed at offset 2.
            let fc_raw = u32_at(plc, 4 * (n + 1) + 8 * i + 2)?;
            let compressed = fc_raw & 0x4000_0000 != 0;
            let fc = fc_raw & 0x3FFF_FFFF;
            let count = (cp_end - cp_start) as usize;
            if compressed {
                let start = (fc / 2) as usize;
                let bytes = slice(word, start, count)?;
                for (k, &b) in bytes.iter().enumerate() {
                    // §2.4.1: compressed text is Windows-1252.
                    let c = bo_encoding::cp1252::decode(b) as u32 as u16;
                    chars.push((c, (start + k) as u32));
                }
            } else {
                let start = fc as usize;
                let bytes = slice(word, start, count * 2)?;
                for k in 0..count {
                    let c = u16::from_le_bytes([bytes[2 * k], bytes[2 * k + 1]]);
                    chars.push((c, (start + 2 * k) as u32));
                }
            }
        }
        Ok(chars)
    }

    /// The istd and the properties of the paragraph with its mark at `fc`.
    fn papx_at(&self, fc: u32) -> (u16, Vec<u8>) {
        let raw = find_run(&self.papx, fc).map_or(&[][..], |i| &self.papx[i].grpprl);
        let istd = u16_at(raw, 0).unwrap_or(0);
        let direct = raw.get(2..).unwrap_or_default();
        // sprmPHugePapx: all of them are in the Data stream; sprmPTableProps: those of the
        // row are (§2.9.209 PrcData).
        let mut out = Vec::new();
        for (sprm, op) in sprms(direct) {
            if !matches!(sprm, 0x6646 | 0x646B) {
                continue;
            }
            let at = u32_at(op, 0).map_or(usize::MAX, |v| v as usize);
            let size = i16_at(&self.data, at).map_or(0, |n| usize::try_from(n).unwrap_or(0));
            if let Ok(more) = slice(&self.data, at.saturating_add(2), size) {
                if sprm == 0x6646 {
                    return (istd, more.to_vec());
                }
                out = direct.to_vec();
                out.extend_from_slice(more);
            }
        }
        if out.is_empty() {
            out = direct.to_vec();
        }
        (istd, out)
    }

    /// The paragraph whose mark is at `fc`: its properties, the character properties of its
    /// style, the list label if it is numbered, its place in the tables.
    pub(crate) fn para_props(&mut self, fc: u32) -> ParaLook {
        let (istd, direct) = self.papx_at(fc);
        let direct = direct.as_slice();
        let style_chp = self.styles.chp(istd, &self.fonts, 0);
        let mut pap = self.resolve_para(istd, direct);
        // sprmPPropRMark: the formats before the change are those before sprmPWall.
        let changed = sprms(direct).iter().rev().find(|(s, _)| *s == 0xC66F);
        let changed = changed.and_then(|(_, op)| prop_mark(op));
        if let (Some(who), Some(old)) = (changed, before_wall(direct, 0x2664)) {
            let old = self.resolve_para(istd, old).props;
            let info = self.revision(who);
            pap.props.change = Some(Box::new(ParaPropsChange { info, old }));
        }
        let mut row = None;
        let depth = if pap.in_table { pap.itap.max(1) } else { 0 };
        if depth > 0 && pap.end == Mark::Row {
            let mut look = RowLook::default();
            // sprmTIstd: the properties of the table style come first.
            let style = sprms(direct).iter().rev().find(|(s, _)| *s == 0x563A);
            if let Some(istd) = style.and_then(|(_, op)| u16_at(op, 0).ok()) {
                self.styles.tapx(istd, &mut look, 0);
            }
            look.apply(direct);
            row = Some(Box::new(look));
        }
        ParaLook {
            props: pap.props,
            chp: style_chp,
            depth,
            end: pap.end,
            row,
        }
    }

    /// The style `istd`, the level of its list and `direct` together.
    fn resolve_para(&mut self, istd: u16, direct: &[u8]) -> Pap {
        // List membership may come from the style or from direct formatting.
        let mut probe = Pap::default();
        if let Some(Some(raw)) = self.styles.styles.get(istd as usize) {
            if raw.stk == 1 {
                apply_pap(&raw.papx, &mut probe);
            }
        }
        apply_pap(direct, &mut probe);
        let mut pap = Pap {
            props: self.styles.pap(istd, 0),
            istd,
            ..Pap::default()
        };
        // §2.9.150 LVL.grpprlPapx sits between the style and direct formatting.
        let level = self.lists.level(probe.ilfo, probe.ilvl);
        if let Some((_, papx)) = level {
            apply_pap(papx, &mut pap);
        }
        apply_pap(direct, &mut pap);
        if let Some((num, papx)) = level {
            beside_level(&mut pap.props, papx);
            pap.props.num = Some(num);
        }
        pap
    }

    pub(crate) fn run_props(&mut self, fc: u32, para_chp: &RunProps) -> Chp {
        let grpprl = find_run(&self.chpx, fc)
            .map(|i| self.chpx[i].grpprl.clone())
            .unwrap_or_default();
        let mut chp = self.resolve_run(&grpprl, para_chp);
        let marks = Marks::read(&grpprl);
        // sprmCWall: the formats before the change are those before it.
        let old = marks.format.and(before_wall(&grpprl, 0x2A83));
        let old = old.map(|g| self.resolve_run(g, para_chp).props);
        self.mark(&mut chp, marks, old);
        chp
    }

    fn resolve_run(&mut self, grpprl: &[u8], para_chp: &RunProps) -> Chp {
        // A character style (sprmCIstd) sits between the paragraph style and direct formatting.
        let mut probe = Chp::default();
        apply_chp(grpprl, &mut probe, para_chp, &self.fonts);
        let base = match probe.istd {
            Some(istd) => self.styles.chp(istd, &self.fonts, 0).inherit(para_chp),
            None => para_chp.clone(),
        };
        let mut chp = Chp {
            props: base.clone(),
            ..Chp::default()
        };
        apply_chp(grpprl, &mut chp, &base, &self.fonts);
        chp
    }
}

/// Merge consecutive items with equal properties into runs.
pub(crate) fn make_paragraph(props: ParaProps, items: &[(Chp, RunContent)]) -> Paragraph {
    let mut runs: Vec<Run> = Vec::new();
    for (chp, item) in items {
        match runs.last_mut() {
            // The marks of a field have a run each, as fldChar is written.
            Some(last)
                if last.props == chp.props
                    && !is_mark(item)
                    && !last.content.last().is_some_and(is_mark) =>
            {
                match (last.content.last_mut(), item) {
                    (Some(RunContent::Text(prev)), RunContent::Text(t)) => prev.push_str(t),
                    _ => last.content.push(item.clone()),
                }
            }
            _ => runs.push(Run {
                props: chp.props.clone(),
                content: vec![item.clone()],
            }),
        }
    }
    Paragraph::new(props, runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprm_sizes() {
        // bold(1 byte) + hps(2 bytes) + sprmCCv (4 bytes) + variable (cb=2)
        let g = [
            0x35, 0x08, 0x01, 0x43, 0x4A, 0x18, 0x00, 0x70, 0x68, 1, 2, 3, 0, 0x00, 0xC6, 2, 9, 9,
        ];
        let s = sprms(&g);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0], (0x0835, &[1u8][..]));
        assert_eq!(s[1], (0x4A43, &[0x18, 0][..]));
        assert_eq!(s[2].1, &[1, 2, 3, 0]);
        assert_eq!(s[3], (0xC600, &[2, 9, 9][..]));
        // truncated operand is dropped, not a panic
        assert_eq!(sprms(&[0x43, 0x4A, 0x18]).len(), 0);
    }

    #[test]
    fn toggles() {
        assert_eq!(toggle(0x81, Some(true)), Some(false));
        assert_eq!(toggle(0x80, Some(true)), Some(true));
        assert_eq!(toggle(1, None), Some(true));
    }
}

/// Builds minimal `.doc` files from scratch (no third-party samples).
#[cfg(test)]
pub(crate) mod build {
    fn put16(v: &mut [u8], off: usize, x: u16) {
        v[off..off + 2].copy_from_slice(&x.to_le_bytes());
    }
    fn put32(v: &mut [u8], off: usize, x: u32) {
        v[off..off + 4].copy_from_slice(&x.to_le_bytes());
    }

    /// PapxInFkp bytes for `istd` + `grpprl` (§2.9.175).
    fn papx_in_fkp(istd: u16, grpprl: &[u8]) -> Vec<u8> {
        let mut data = istd.to_le_bytes().to_vec();
        data.extend_from_slice(grpprl);
        if data.len() % 2 == 1 {
            let mut v = vec![data.len().div_ceil(2) as u8];
            v.extend(data);
            v
        } else {
            let mut v = vec![0, (data.len() / 2) as u8];
            v.extend(data);
            v
        }
    }

    fn std_entry(name: &str, stk: u16, base: u16, upx: &[Vec<u8>]) -> Vec<u8> {
        let mut s = vec![0u8; 10];
        put16(&mut s, 2, stk | (base << 4));
        put16(&mut s, 4, upx.len() as u16);
        s.extend((name.encode_utf16().count() as u16).to_le_bytes());
        for u in name.encode_utf16() {
            s.extend(u.to_le_bytes());
        }
        s.extend([0, 0]);
        for u in upx {
            s.extend((u.len() as u16).to_le_bytes());
            s.extend(u);
            if u.len() % 2 == 1 {
                s.push(0);
            }
        }
        let mut out = (s.len() as u16).to_le_bytes().to_vec();
        out.extend(s);
        out
    }

    /// Paragraph texts of [`sample_doc`] before conversion, for documentation.
    pub const TCVN3_TEXT: &str = "Việt Nam";

    /// A `.doc` with: a heading style (centred, bold), direct bold run,
    /// paragraph spacing, a PAGE field, a two-item numbered list, a TCVN3
    /// (.VnTime) run, a Unicode piece with direct font size, and A4 page setup.
    pub fn sample_doc() -> Vec<u8> {
        let tcvn = bo_encoding::unicode_to_tcvn3(TCVN3_TEXT);
        let mut piece0: Vec<u8> = Vec::new();
        piece0.extend(b"Heading\r"); // 0..8
        piece0.extend(b"Hello bold\r"); // 8..19
        piece0.extend(b"\x13 PAGE \x141\x15\r"); // 19..30
        piece0.extend(b"First\r"); // 30..36
        piece0.extend(b"Second\r"); // 36..43
        piece0.extend(&tcvn); // 43..
        piece0.push(b'\r');
        let n0 = piece0.len() as u32;
        let piece1: Vec<u16> = "Tiếng Việt\r".encode_utf16().collect();
        let n1 = piece1.len() as u32;
        let ccp = n0 + n1;

        // ---- WordDocument ----
        let mut w = vec![0u8; 3584];
        put16(&mut w, 0, 0xA5EC);
        put16(&mut w, 2, 0x00C1);
        put16(&mut w, 10, 0x0200); // fWhichTblStm
        put16(&mut w, 32, 14);
        put16(&mut w, 62, 22);
        put32(&mut w, 76, ccp);
        put16(&mut w, 152, 93);
        let fc0 = 1024u32;
        w[1024..1024 + piece0.len()].copy_from_slice(&piece0);
        let fc1 = 1400u32;
        for (k, u) in piece1.iter().enumerate() {
            put16(&mut w, 1400 + 2 * k, *u);
        }
        let end0 = fc0 + n0;
        let end1 = fc1 + 2 * n1;
        let tc = fc0 + 43; // start of the TCVN3 run

        // CHPX FKP at page 4
        let page = 2048;
        let rgfc = [fc0, fc0 + 14, fc0 + 18, tc, end0, fc1, end1];
        let crun = rgfc.len() - 1;
        for (i, fc) in rgfc.iter().enumerate() {
            put32(&mut w, page + 4 * i, *fc);
        }
        let grpprls: [&[u8]; 3] = [
            &[0x35, 0x08, 0x01],       // bold
            &[0x4F, 0x4A, 0x01, 0x00], // font 1 (.VnTime)
            &[0x43, 0x4A, 28, 0],      // 14 pt
        ];
        let mut at = 256;
        let mut offs = Vec::new();
        for g in grpprls {
            offs.push((at / 2) as u8);
            w[page + at] = g.len() as u8;
            w[page + at + 1..page + at + 1 + g.len()].copy_from_slice(g);
            at += (1 + g.len()).next_multiple_of(2);
        }
        let rgb = [0, offs[0], 0, offs[1], 0, offs[2]];
        for (i, b) in rgb.iter().enumerate() {
            w[page + 4 * (crun + 1) + i] = *b;
        }
        w[page + 511] = crun as u8;

        // PAPX FKP at page 5
        let page = 2560;
        let list = [0x0B, 0x46, 1, 0, 0x0A, 0x26, 0];
        let paras: [(u32, Option<Vec<u8>>); 8] = [
            (fc0, Some(papx_in_fkp(1, &[]))),
            (fc0 + 8, Some(papx_in_fkp(0, &[0x14, 0xA4, 240, 0]))),
            (fc0 + 19, Some(papx_in_fkp(0, &[]))),
            (fc0 + 30, Some(papx_in_fkp(0, &list))),
            (fc0 + 36, Some(papx_in_fkp(0, &list))),
            (fc0 + 43, Some(papx_in_fkp(0, &[]))),
            (end0, None),
            (fc1, Some(papx_in_fkp(0, &[0x5E, 0x84, 0xD0, 0x02]))),
        ];
        let cpara = paras.len();
        for (i, (fc, _)) in paras.iter().enumerate() {
            put32(&mut w, page + 4 * i, *fc);
        }
        put32(&mut w, page + 4 * cpara, end1);
        let mut at = 200;
        for (i, (_, papx)) in paras.iter().enumerate() {
            if let Some(p) = papx {
                w[page + 4 * (cpara + 1) + 13 * i] = (at / 2) as u8;
                w[page + at..page + at + p.len()].copy_from_slice(p);
                at += p.len() + p.len() % 2;
            }
        }
        w[page + 511] = cpara as u8;

        // Sepx at 3072: A4 portrait, margins 20/20/30/15 mm
        let sep: [(u16, u16); 6] = [
            (0xB01F, 11_906),
            (0xB020, 16_838),
            (0xB021, 1701),
            (0xB022, 850),
            (0x9023, 1134),
            (0x9024, 1134),
        ];
        put16(&mut w, 3072, (sep.len() * 4) as u16);
        for (i, (sprm, v)) in sep.iter().enumerate() {
            put16(&mut w, 3074 + 4 * i, *sprm);
            put16(&mut w, 3076 + 4 * i, *v);
        }

        // ---- 1Table ----
        let mut t: Vec<u8> = Vec::new();
        let mut fib_entries: Vec<(usize, u32, u32)> = Vec::new();
        let mut add = |t: &mut Vec<u8>, idx: usize, data: &[u8]| {
            fib_entries.push((idx, t.len() as u32, data.len() as u32));
            t.extend_from_slice(data);
        };
        // STSH
        let mut stsh = 18u16.to_le_bytes().to_vec();
        let mut stshi = vec![0u8; 18];
        put16(&mut stshi, 0, 2);
        put16(&mut stshi, 2, 10);
        stsh.extend(stshi);
        stsh.extend(std_entry(
            "Normal",
            1,
            0x0FFF,
            &[vec![0, 0], vec![0x43, 0x4A, 24, 0]],
        ));
        stsh.extend(std_entry(
            "Heading",
            1,
            0,
            &[vec![1, 0, 0x61, 0x24, 1], vec![0x35, 0x08, 0x01]],
        ));
        add(&mut t, super::fcl::STSHF, &stsh);
        // SttbfFfn
        let mut ffn = 2u16.to_le_bytes().to_vec();
        ffn.extend(0u16.to_le_bytes());
        for name in ["Times New Roman", ".VnTime"] {
            let mut f = vec![0u8; 39];
            for u in name.encode_utf16() {
                f.extend(u.to_le_bytes());
            }
            f.extend([0, 0]);
            ffn.push(f.len() as u8);
            ffn.extend(f);
        }
        add(&mut t, super::fcl::STTBF_FFN, &ffn);
        // PlcfSed
        let mut sed = 0u32.to_le_bytes().to_vec();
        sed.extend(ccp.to_le_bytes());
        sed.extend(0u16.to_le_bytes());
        sed.extend(3072u32.to_le_bytes());
        sed.extend(0u16.to_le_bytes());
        sed.extend(0xFFFF_FFFFu32.to_le_bytes());
        add(&mut t, super::fcl::PLCF_SED, &sed);
        // PlcBteChpx / PlcBtePapx
        let bte = |pn: u32| {
            let mut v = fc0.to_le_bytes().to_vec();
            v.extend(end1.to_le_bytes());
            v.extend(pn.to_le_bytes());
            v
        };
        add(&mut t, super::fcl::PLCF_BTE_CHPX, &bte(4));
        add(&mut t, super::fcl::PLCF_BTE_PAPX, &bte(5));
        // CLX with two pieces
        let mut plc = 0u32.to_le_bytes().to_vec();
        plc.extend(n0.to_le_bytes());
        plc.extend(ccp.to_le_bytes());
        for fc in [(fc0 * 2) | 0x4000_0000, fc1] {
            plc.extend(0u16.to_le_bytes());
            plc.extend(fc.to_le_bytes());
            plc.extend(0u16.to_le_bytes());
        }
        let mut clx = vec![0x02];
        clx.extend((plc.len() as u32).to_le_bytes());
        clx.extend(plc);
        add(&mut t, super::fcl::CLX, &clx);
        // PlfLst: one simple list (lsid 7), LVL "%1." decimal from 1, indent 720 / hanging 360
        let mut lst = 1i16.to_le_bytes().to_vec();
        let mut lstf = 7i32.to_le_bytes().to_vec();
        lstf.extend(0i32.to_le_bytes());
        for _ in 0..9 {
            lstf.extend(0x0FFFu16.to_le_bytes());
        }
        lstf.extend([1, 0]);
        lst.extend(lstf);
        let lcb_lst = lst.len();
        let mut lvl = 1i32.to_le_bytes().to_vec();
        lvl.extend([0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        lvl.extend(0i32.to_le_bytes());
        lvl.extend(0u32.to_le_bytes());
        let papx = [0x5E, 0x84, 0xD0, 0x02, 0x60, 0x84, 0x98, 0xFE];
        lvl.extend([0, papx.len() as u8, 0, 0]);
        lvl.extend(papx);
        lvl.extend(2u16.to_le_bytes());
        lvl.extend(0u16.to_le_bytes());
        lvl.extend(u16::from(b'.').to_le_bytes());
        let fc_lst = t.len() as u32;
        t.extend(&lst);
        t.extend(&lvl);
        fib_entries.push((super::fcl::PLF_LST, fc_lst, lcb_lst as u32));
        let mut lfo = 1i32.to_le_bytes().to_vec();
        lfo.extend(7i32.to_le_bytes());
        lfo.extend([0u8; 12]);
        lfo.extend(0xFFFF_FFFFu32.to_le_bytes());
        let fc_lfo = t.len() as u32;
        t.extend(&lfo);
        fib_entries.push((super::fcl::PLF_LFO, fc_lfo, lfo.len() as u32));

        for (idx, fc, lcb) in fib_entries {
            put32(&mut w, 154 + 8 * idx, fc);
            put32(&mut w, 154 + 8 * idx + 4, lcb);
        }
        crate::test_util::cfb_file(&[("/WordDocument", w), ("/1Table", t)], &[])
    }

    /// A `.doc` of Unicode paragraphs ([MS-DOC] §2.4.1: one piece of UTF-16
    /// text): the first paragraph is a centred bold title (sprmPJc80 0x2403,
    /// sprmCFBold 0x0835), the others use `jc` (0 left, 1 centre, 2 right,
    /// 3 justify) and 6 pt after (sprmPDyaAfter 0xA414); A4 with 2 cm margins.
    pub fn simple_doc(paras: &[&str], jc: u8, font: &str, half_points: u16) -> Vec<u8> {
        let text: String = paras.iter().flat_map(|p| [*p, "\r"]).collect();
        let units: Vec<u16> = text.encode_utf16().collect();
        let ccp = units.len() as u32;
        let mut w = vec![0u8; 4096 + 2 * units.len().next_multiple_of(256)];
        put16(&mut w, 0, 0xA5EC);
        put16(&mut w, 2, 0x00C1);
        put16(&mut w, 10, 0x0200); // fWhichTblStm: 1Table
        put16(&mut w, 32, 14);
        put16(&mut w, 62, 22);
        put32(&mut w, 76, ccp);
        put16(&mut w, 152, 93);
        let fc = 4096u32;
        for (k, u) in units.iter().enumerate() {
            put16(&mut w, 4096 + 2 * k, *u);
        }
        let end = fc + 2 * ccp;
        // Paragraph starts (file offsets) and the end of the title paragraph.
        let mut starts = vec![fc];
        let mut at = fc;
        for p in paras {
            at += 2 * (p.encode_utf16().count() as u32 + 1);
            starts.push(at);
        }
        let title_end = starts[1];

        // CHPX FKP at page 4: bold title, then plain text.
        let page = 2048;
        let rgfc = [fc, title_end, end];
        for (i, x) in rgfc.iter().enumerate() {
            put32(&mut w, page + 4 * i, *x);
        }
        let bold: &[u8] = &[0x35, 0x08, 0x01];
        w[page + 256] = bold.len() as u8;
        w[page + 257..page + 257 + bold.len()].copy_from_slice(bold);
        w[page + 4 * 3] = 128; // first run → offset 256 / 2
        w[page + 4 * 3 + 1] = 0; // second run: no properties
        w[page + 511] = 2;

        // PAPX FKP at page 5: one entry per paragraph.
        let page = 2560;
        let n = paras.len();
        for (i, x) in starts.iter().enumerate() {
            put32(&mut w, page + 4 * i, *x);
        }
        let title = papx_in_fkp(0, &[0x03, 0x24, 1, 0x14, 0xA4, 240, 0]);
        let body = papx_in_fkp(0, &[0x03, 0x24, jc, 0x14, 0xA4, 120, 0]);
        let (mut off, mut off_body) = (200usize, 0usize);
        for (k, p) in [&title, &body].into_iter().enumerate() {
            w[page + off..page + off + p.len()].copy_from_slice(p);
            if k == 1 {
                off_body = off;
            }
            if k == 0 {
                w[page + 4 * (n + 1)] = (off / 2) as u8;
            }
            off += p.len() + p.len() % 2;
        }
        for i in 1..n {
            w[page + 4 * (n + 1) + 13 * i] = (off_body / 2) as u8;
        }
        w[page + 511] = n as u8;

        // Sepx at 3072: A4 portrait, 2 cm margins (1134 twips).
        let sep: [(u16, u16); 6] = [
            (0xB01F, 11_906),
            (0xB020, 16_838),
            (0xB021, 1134),
            (0xB022, 1134),
            (0x9023, 1134),
            (0x9024, 1134),
        ];
        put16(&mut w, 3072, (sep.len() * 4) as u16);
        for (i, (sprm, v)) in sep.iter().enumerate() {
            put16(&mut w, 3074 + 4 * i, *sprm);
            put16(&mut w, 3076 + 4 * i, *v);
        }

        // ---- 1Table ----
        let mut t: Vec<u8> = Vec::new();
        let mut fib: Vec<(usize, u32, u32)> = Vec::new();
        let mut add = |t: &mut Vec<u8>, idx: usize, data: &[u8]| {
            fib.push((idx, t.len() as u32, data.len() as u32));
            t.extend_from_slice(data);
        };
        // STSH: Normal with the font and size (sprmCRgFtc0 0x4A4F, sprmCHps 0x4A43).
        let mut stsh = 18u16.to_le_bytes().to_vec();
        let mut stshi = vec![0u8; 18];
        put16(&mut stshi, 0, 1);
        put16(&mut stshi, 2, 10);
        stsh.extend(stshi);
        let hps = half_points.to_le_bytes();
        stsh.extend(std_entry(
            "Normal",
            1,
            0x0FFF,
            &[
                vec![0, 0],
                vec![0x4F, 0x4A, 0, 0, 0x43, 0x4A, hps[0], hps[1]],
            ],
        ));
        add(&mut t, super::fcl::STSHF, &stsh);
        // SttbfFfn: one font.
        let mut ffn = 1u16.to_le_bytes().to_vec();
        ffn.extend(0u16.to_le_bytes());
        let mut f = vec![0u8; 39];
        for u in font.encode_utf16() {
            f.extend(u.to_le_bytes());
        }
        f.extend([0, 0]);
        ffn.push(f.len() as u8);
        ffn.extend(f);
        add(&mut t, super::fcl::STTBF_FFN, &ffn);
        // PlcfSed: one section.
        let mut sed = 0u32.to_le_bytes().to_vec();
        sed.extend(ccp.to_le_bytes());
        sed.extend(0u16.to_le_bytes());
        sed.extend(3072u32.to_le_bytes());
        sed.extend(0u16.to_le_bytes());
        sed.extend(0xFFFF_FFFFu32.to_le_bytes());
        add(&mut t, super::fcl::PLCF_SED, &sed);
        let bte = |pn: u32| {
            let mut v = fc.to_le_bytes().to_vec();
            v.extend(end.to_le_bytes());
            v.extend(pn.to_le_bytes());
            v
        };
        add(&mut t, super::fcl::PLCF_BTE_CHPX, &bte(4));
        add(&mut t, super::fcl::PLCF_BTE_PAPX, &bte(5));
        // CLX: one Unicode piece.
        let mut plc = 0u32.to_le_bytes().to_vec();
        plc.extend(ccp.to_le_bytes());
        plc.extend(0u16.to_le_bytes());
        plc.extend(fc.to_le_bytes());
        plc.extend(0u16.to_le_bytes());
        let mut clx = vec![0x02];
        clx.extend((plc.len() as u32).to_le_bytes());
        clx.extend(plc);
        add(&mut t, super::fcl::CLX, &clx);
        for (idx, fc, lcb) in fib {
            put32(&mut w, 154 + 8 * idx, fc);
            put32(&mut w, 154 + 8 * idx + 4, lcb);
        }
        crate::test_util::cfb_file(&[("/WordDocument", w), ("/1Table", t)], &[])
    }
}

#[cfg(test)]
mod read_tests {
    use super::*;

    // source: [MS-DOC] §2.4.1 (one Unicode piece), §2.6.2 sprmPJc80, §2.6.1 sprmCFBold
    #[test]
    fn reads_simple_unicode_doc() {
        let bytes = build::simple_doc(&["TIÊU ĐỀ", "Đoạn một", "Đoạn hai"], 2, "Arial", 24);
        let doc = read_doc(&bytes).unwrap();
        let paras: Vec<&bo_model::Paragraph> = doc.sections[0]
            .blocks
            .iter()
            .filter_map(bo_model::Block::as_paragraph)
            .collect();
        let texts: Vec<String> = paras.iter().map(|p| p.plain_text()).collect();
        assert_eq!(texts, ["TIÊU ĐỀ", "Đoạn một", "Đoạn hai"]);
        assert_eq!(paras[0].props.align, Some(bo_model::Alignment::Center));
        assert_eq!(paras[1].props.align, Some(bo_model::Alignment::Right));
        assert_eq!(paras[0].runs[0].props.bold, Some(true));
        assert_ne!(paras[1].runs[0].props.bold, Some(true));
    }

    #[test]
    fn tells_what_it_does_not_read() {
        let lost = |b: &[u8]| Vec::from_iter(read_doc_lost(b).unwrap().1);
        assert_eq!(lost(&build::simple_doc(&["a", "b"], 0, "Arial", 24)), []);
        assert_eq!(
            lost(&build::sample_doc()),
            [DocLost::Fields, DocLost::Numbering]
        );
    }

    #[test]
    fn reads_built_doc() {
        let doc = read_doc(&build::sample_doc()).unwrap();
        let paras: Vec<&Paragraph> = doc.paragraphs().collect();
        let texts: Vec<String> = paras.iter().map(|p| p.plain_text()).collect();
        assert_eq!(
            texts,
            vec![
                "Heading",
                "Hello bold",
                "1",
                "First",
                "Second",
                build::TCVN3_TEXT,
                "Tiếng Việt"
            ]
        );
        assert_eq!(doc.default_run.font.as_deref(), Some("Times New Roman"));
        // heading style: centred + bold, inherits 12 pt from Normal
        assert_eq!(paras[0].props.align, Some(Alignment::Center));
        assert_eq!(paras[0].runs[0].props.bold, Some(true));
        assert_eq!(paras[0].runs[0].props.size, Some(HalfPoints(24)));
        // direct bold run inside a plain paragraph
        assert_eq!(paras[1].runs.len(), 2);
        assert_eq!(paras[1].runs[1].props.bold, Some(true));
        assert_ne!(paras[1].runs[0].props.bold, Some(true));
        assert_eq!(paras[1].props.space_after, Some(Twips(240)));
        // list indentation from the LVL
        let num = Some(bo_model::NumRef { num_id: 1, ilvl: 0 });
        assert_eq!([paras[3].props.num, paras[4].props.num], [num; 2]);
        assert_eq!(paras[3].props.indent_left, None);
        let level = &doc.numbering.abstracts[0].levels[0];
        assert_eq!((level.text.as_str(), level.start), ("%1.", 1));
        assert_eq!(level.ppr.indent_left, Some(Twips(720)));
        assert_eq!(level.ppr.indent_first_line, Some(Twips(-360)));
        // Unicode piece with direct size and indent
        assert_eq!(paras[6].runs[0].props.size, Some(HalfPoints(28)));
        assert_eq!(paras[6].props.indent_left, Some(Twips(720)));
        // A4 page setup from the SEPX
        assert_eq!(doc.sections.len(), 1);
        assert_eq!(doc.sections[0].page, PageSetup::default());
    }

    #[test]
    fn legacy_conversion_can_be_disabled() {
        let doc = read_doc_with(
            &build::sample_doc(),
            &DocOptions {
                convert_legacy_vietnamese: false,
            },
        )
        .unwrap();
        let t = doc.paragraphs().nth(5).unwrap().plain_text();
        assert_ne!(t, build::TCVN3_TEXT);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]
        #[test]
        fn mutated_doc_never_panics(pos in 0usize..8192, val in proptest::num::u8::ANY) {
            let bytes = build::sample_doc();
            let mut cfb = crate::Cfb::open(&bytes).unwrap();
            let mut w = cfb.read("/WordDocument").unwrap();
            let mut t = cfb.read("/1Table").unwrap();
            if pos < 4096 {
                let i = pos % w.len();
                w[i] = val;
            } else {
                let i = pos % t.len();
                t[i] = val;
            }
            if let Ok(fib) = Fib::parse(&w) {
                if let Ok(r) = Reader::new(&w, &t, &fib) {
                    let _ = r.document();
                }
            }
        }

        #[test]
        fn random_bytes_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..2048)) {
            let _ = read_doc(&data);
            if let Ok(fib) = Fib::parse(&data) {
                if let Ok(r) = Reader::new(&data, &data, &fib) {
                    let _ = r.document();
                }
            }
        }
    }
}
