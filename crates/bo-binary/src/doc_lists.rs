//! Lists of a `.doc` ([MS-DOC] §2.9.147 LSTF, §2.9.150 LVL, §2.9.151 LVLF, §2.9.131 LFO,
//! §2.9.133 LFOLVL) as the numbering of the model (ECMA-376 Part 1, §17.9).

use crate::bytes::{i16_at, i32_at, slice, u16_at, u32_at, u8_at};
use crate::doc_format::{apply_chp, apply_pap, Chp, Pap};
use crate::doc_section::number_format;
use crate::doc_styles::Stylesheet;
use bo_model::{
    AbstractNum, Alignment, Level, Num, NumFormat, NumRef, Numbering, ParaProps, RunProps,
    StyleKind,
};
use std::collections::HashMap;

/// Maximum number of lists read.
const MAX_LISTS: usize = 4096;

#[derive(Debug, Clone, Default)]
struct Lvl {
    start: i32,
    /// §2.2.1.3 MSONFC of [MS-OSHARED].
    nfc: u8,
    /// The style that puts its paragraphs on the level (LSTF.rgistdPara).
    style: Option<u16>,
    /// Alignment, legal numbers, no restart.
    flags: u8,
    /// 0 = tab, 1 = space, 2 = nothing.
    follow: u8,
    restart: u8,
    papx: Vec<u8>,
    chpx: Vec<u8>,
    /// Number text template; code units < 9 are level placeholders.
    xst: Vec<u16>,
}

/// §2.9.131 LFO: a list and the levels it changes.
#[derive(Debug, Clone, Default)]
struct Lfo {
    lsid: i32,
    starts: Vec<(u8, i32)>,
    levels: Vec<(usize, Lvl)>,
}

#[derive(Debug, Default)]
pub(crate) struct Lists {
    /// The lists in file order: lsid and levels.
    lists: Vec<(i32, Vec<Lvl>)>,
    by_lsid: HashMap<i32, usize>,
    /// Index = ilfo - 1.
    lfo: Vec<Lfo>,
}

impl Lists {
    /// `plf_lst` is the table stream from fcPlfLst on (§2.9.191 PlfLst followed
    /// by the LVLs), `lcb_lst` the size of PlfLst itself.
    pub fn parse(plf_lst: &[u8], lcb_lst: usize, plf_lfo: &[u8]) -> Lists {
        let mut out = Lists::default();
        let Ok(count) = i16_at(plf_lst, 0) else {
            return out;
        };
        let count = usize::try_from(count).unwrap_or(0).min(MAX_LISTS);
        let mut at = lcb_lst.max(2 + 28 * count);
        for i in 0..count {
            let o = 2 + 28 * i;
            let (Ok(lsid), Ok(flags)) = (i32_at(plf_lst, o), u8_at(plf_lst, o + 26)) else {
                break;
            };
            // LSTF.fSimpleList: one level instead of nine
            let n = if flags & 1 != 0 { 1 } else { 9 };
            let mut levels = Vec::with_capacity(n);
            for k in 0..n {
                let Some((mut lvl, used)) = level(plf_lst, at) else {
                    break;
                };
                lvl.style = u16_at(plf_lst, o + 8 + 2 * k).ok().filter(|s| *s < 0x0FFF);
                levels.push(lvl);
                at += used;
            }
            out.by_lsid.insert(lsid, out.lists.len());
            out.lists.push((lsid, levels));
        }
        out.lfo = overrides(plf_lfo).unwrap_or_default();
        out
    }

    /// The level a paragraph with sprmPIlfo and sprmPIlvl is on: its reference, and the
    /// properties its paragraphs take from it.
    pub fn level(&self, ilfo: u16, ilvl: u8) -> Option<(NumRef, &[u8])> {
        let lfo = self.lfo.get(usize::from(ilfo).checked_sub(1)?)?;
        let levels = &self.lists[*self.by_lsid.get(&lfo.lsid)?].1;
        let k = usize::from(ilvl).min(levels.len().checked_sub(1)?);
        let own = lfo.levels.iter().find(|(n, _)| *n == k).map(|(_, l)| l);
        let num = NumRef {
            num_id: i32::from(ilfo),
            ilvl: u8::try_from(k).unwrap_or(0),
        };
        Some((num, &own.unwrap_or(&levels[k]).papx))
    }

    /// All of it as the numbering part has it.
    pub fn numbering(&self, fonts: &[String], styles: &Stylesheet) -> Numbering {
        let define = |id: usize, levels: &[Lvl]| AbstractNum {
            id: i32::try_from(id).unwrap_or(0),
            levels: (levels.iter().enumerate())
                .map(|(k, l)| model_level(k, l, fonts, styles))
                .collect(),
        };
        let mut out = Numbering {
            abstracts: (self.lists.iter().enumerate())
                .map(|(id, (_, levels))| define(id, levels))
                .collect(),
            ..Numbering::default()
        };
        for (k, lfo) in self.lfo.iter().enumerate() {
            let Some(&list) = self.by_lsid.get(&lfo.lsid) else {
                continue;
            };
            let mut id = list;
            if !lfo.levels.is_empty() {
                // Levels of its own: a definition of its own.
                let mut levels = self.lists[list].1.clone();
                for (n, l) in &lfo.levels {
                    if let Some(have) = levels.get_mut(*n) {
                        let style = have.style;
                        have.clone_from(l);
                        have.style = style;
                    }
                }
                id = out.abstracts.len();
                out.abstracts.push(define(id, &levels));
            }
            out.nums.push(Num {
                id: i32::try_from(k + 1).unwrap_or(0),
                abstract_id: i32::try_from(id).unwrap_or(0),
                start_overrides: lfo.starts.clone(),
            });
        }
        out
    }
}

/// The LVL at `at` and its size.
fn level(d: &[u8], at: usize) -> Option<(Lvl, usize)> {
    let lvlf = slice(d, at, 28).ok()?;
    let (chpx, papx) = (usize::from(lvlf[24]), usize::from(lvlf[25]));
    let mut p = at + 28;
    let papx = slice(d, p, papx).ok()?.to_vec();
    p += papx.len();
    let chpx = slice(d, p, chpx).ok()?.to_vec();
    p += chpx.len();
    // §2.9.326 Xst
    let len = usize::from(u16_at(d, p).ok()?);
    let xst = (slice(d, p + 2, len * 2).ok()?.chunks_exact(2))
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    p += 2 + len * 2;
    let lvl = Lvl {
        style: None,
        start: i32_at(lvlf, 0).ok()?,
        nfc: lvlf[4],
        flags: lvlf[5],
        follow: lvlf[15],
        restart: lvlf[26],
        papx,
        chpx,
        xst,
    };
    Some((lvl, p - at))
}

/// §2.9.192 PlfLfo: a count, the LFOs (16 bytes), then an LFOData for each.
fn overrides(d: &[u8]) -> Option<Vec<Lfo>> {
    let n = usize::try_from(i32_at(d, 0).ok()?).ok()?.min(MAX_LISTS);
    let mut out: Vec<Lfo> = (0..n)
        .map_while(|k| {
            Some(Lfo {
                lsid: i32_at(d, 4 + 16 * k).ok()?,
                ..Lfo::default()
            })
        })
        .collect();
    let mut at = 4 + 16 * n;
    for (k, lfo) in out.iter_mut().enumerate() {
        // §2.9.132 LFOData: the position of the first paragraph, then the levels.
        at += 4;
        for _ in 0..u8_at(d, 4 + 16 * k + 12).unwrap_or(0) {
            let (Ok(start), Ok(bits)) = (i32_at(d, at), u32_at(d, at + 4)) else {
                break;
            };
            at += 8;
            let ilvl = u8::try_from(bits & 15).unwrap_or(0).min(8);
            if bits & 0x20 != 0 {
                let Some((lvl, used)) = level(d, at) else {
                    break;
                };
                at += used;
                lfo.levels.push((usize::from(ilvl), lvl));
            } else if bits & 0x10 != 0 {
                lfo.starts.push((ilvl, start));
            }
        }
    }
    Some(out)
}

fn model_level(k: usize, l: &Lvl, fonts: &[String], styles: &Stylesheet) -> Level {
    let mut text = String::new();
    let mut plain: Vec<u16> = Vec::new();
    for &u in &l.xst {
        if u < 9 {
            text.push_str(&String::from_utf16_lossy(&plain));
            plain.clear();
            text.push('%');
            text.push(char::from(b'1' + u.to_le_bytes()[0]));
        } else {
            plain.push(u);
        }
    }
    text.push_str(&String::from_utf16_lossy(&plain));
    let mut ppr = Pap::default();
    apply_pap(&l.papx, &mut ppr);
    let mut rpr = Chp::default();
    apply_chp(&l.chpx, &mut rpr, &RunProps::default(), fonts);
    Level {
        ilvl: u8::try_from(k).unwrap_or(8),
        start: l.start.max(0),
        format: if l.nfc == 0 {
            NumFormat::Decimal
        } else {
            number_format(u16::from(l.nfc))
        },
        text,
        align: match l.flags & 3 {
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Left,
        },
        ppr: ppr.props,
        rpr: rpr.props,
        // fNoRestart: only after the levels before this one (0: never).
        restart: (l.flags & 8 != 0).then_some(l.restart),
        suffix: match l.follow {
            1 => "space",
            2 => "nothing",
            _ => "tab",
        }
        .to_owned(),
        pstyle: (l.style).and_then(|s| styles.id(s, StyleKind::Paragraph)),
        is_lgl: l.flags & 4 != 0,
        picture: None,
    }
}

/// The formats a paragraph has besides those its level gives it.
pub(crate) fn beside_level(props: &mut ParaProps, papx: &[u8]) {
    let mut level = Pap::default();
    apply_pap(papx, &mut level);
    let level = level.props;
    let own = |v: &mut Option<bo_model::Twips>, of: Option<bo_model::Twips>| {
        if of.is_some() && *v == of {
            *v = None;
        }
    };
    own(&mut props.indent_left, level.indent_left);
    own(&mut props.indent_right, level.indent_right);
    own(&mut props.indent_first_line, level.indent_first_line);
    if props.tabs == level.tabs {
        props.tabs = None;
    }
}
