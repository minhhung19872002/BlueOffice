//! The styles of a `.doc` ([MS-DOC] §2.9.271 STSH, §2.9.258 STD) as those of the model
//! (ECMA-376 Part 1, §17.7.4.17 style).

use crate::bytes::{slice, u16_at};
use crate::doc_format::{apply_chp, apply_pap, Chp, Pap};
use crate::doc_lists::Lists;
use crate::doc_table::RowLook;
use crate::Result;
use bo_model::{RunProps, Style, StyleKind, StyleSheet};
use std::collections::{HashMap, HashSet};

/// Maximum depth of style inheritance.
const MAX_STYLE_DEPTH: usize = 16;
/// §2.9.259 StdfBase: no style.
const ISTD_NIL: u16 = 0x0FFF;

#[derive(Debug, Clone, Default)]
struct StyleRaw {
    /// The number of a built-in style, 0x0FFE for the user's own.
    sti: u16,
    /// 1 paragraph, 2 character, 3 table, 4 numbering.
    stk: u8,
    base: u16,
    next: u16,
    link: u16,
    /// §2.9.99 GRFSTD
    flags: u16,
    priority: Option<u16>,
    name: String,
    id: String,
    papx: Vec<u8>,
    chpx: Vec<u8>,
    tapx: Vec<u8>,
}

#[derive(Debug, Default)]
pub(crate) struct Stylesheet {
    styles: Vec<Option<StyleRaw>>,
    /// Fonts of text with none of its own: ASCII, East Asia, others, complex scripts.
    pub default_fonts: [Option<u16>; 4],
    resolved: HashMap<u16, RunProps>,
}

impl Stylesheet {
    pub(crate) fn parse(data: &[u8]) -> Stylesheet {
        let mut out = Self::try_parse(data).unwrap_or_default();
        out.name_all();
        out
    }

    fn try_parse(d: &[u8]) -> Result<Stylesheet> {
        let mut out = Stylesheet::default();
        if d.is_empty() {
            return Ok(out);
        }
        // §2.9.270 STSHI, with §2.9.273 Stshif first
        let cb_stshi = u16_at(d, 0)? as usize;
        let stshi = slice(d, 2, cb_stshi)?;
        let cstd = u16_at(stshi, 0)? as usize;
        let cb_base = u16_at(stshi, 2)? as usize;
        out.default_fonts = [12, 14, 16, 18].map(|at| u16_at(stshi, at).ok());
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
            out.styles.push(parse_std(std, cb_base).ok());
        }
        Ok(out)
    }

    /// Gives each style the id it goes by, none twice.
    fn name_all(&mut self) {
        let mut seen = HashSet::new();
        for (istd, s) in self.styles.iter_mut().enumerate() {
            let Some(s) = s else { continue };
            // §17.7.4.9 name: the built-in styles go by their English names.
            match s.sti {
                0 if istd == 0 => s.name = "Normal".into(),
                n @ 1..=9 => s.name = format!("heading {n}"),
                n @ 19..=27 => s.name = format!("toc {}", n - 18),
                _ => {}
            }
            if s.name.is_empty() {
                s.name = format!("Style {istd}");
            }
            let mut id = style_id(&s.name);
            if id.is_empty() || !seen.insert(id.to_lowercase()) {
                id = format!("{id}S{istd}");
                seen.insert(id.to_lowercase());
            }
            s.id = id;
        }
    }

    fn get(&self, istd: u16) -> Option<&StyleRaw> {
        self.styles.get(usize::from(istd))?.as_ref()
    }

    /// The styles `istd` is made of, itself first.
    fn chain(&self, istd: u16) -> impl Iterator<Item = &StyleRaw> {
        let next = move |s: &&StyleRaw| self.get(s.base);
        std::iter::successors(self.get(istd), next).take(MAX_STYLE_DEPTH)
    }

    /// The table properties of style `istd` and those it is based on.
    pub(crate) fn tapx(&self, istd: u16, look: &mut RowLook) {
        for s in Vec::from_iter(self.chain(istd)).into_iter().rev() {
            look.apply(&s.tapx);
        }
    }

    /// The character properties style `istd` gives, with those it is based on.
    pub(crate) fn chp(&mut self, istd: u16, fonts: &[String]) -> RunProps {
        if let Some(r) = self.resolved.get(&istd) {
            return r.clone();
        }
        let all = self.together(istd, fonts);
        self.resolved.insert(istd, all.clone());
        all
    }

    fn together(&self, istd: u16, fonts: &[String]) -> RunProps {
        let mut all = RunProps::default();
        for s in Vec::from_iter(self.chain(istd)).into_iter().rev() {
            let mut own = Chp::default();
            apply_chp(&s.chpx, &mut own, &all, fonts);
            all = own.props.inherit(&all);
        }
        all
    }

    /// The list and the level style `istd` puts its paragraphs in.
    pub(crate) fn list(&self, istd: u16) -> (Option<u16>, Option<u8>) {
        let (mut ilfo, mut ilvl) = (None, None);
        for s in self.chain(istd) {
            let mut pap = Pap::default();
            apply_pap(&s.papx, &mut pap);
            ilfo = ilfo.or(pap.ilfo);
            ilvl = ilvl.or(pap.ilvl);
        }
        (ilfo, ilvl)
    }

    /// What `w:pStyle` or `w:rStyle` says for style `istd`; nothing for the default ones.
    pub(crate) fn id(&self, istd: u16, kind: StyleKind) -> Option<String> {
        let s = self.get(istd)?;
        (kind_of(s.stk) == Some(kind) && !is_default(istd, s)).then(|| s.id.clone())
    }

    /// All of them as the styles part has them.
    pub(crate) fn sheet(&self, fonts: &[String], lists: &Lists) -> StyleSheet {
        let id = |istd: u16| self.get(istd).map(|s| s.id.clone());
        let mut out = StyleSheet::default();
        for (istd, s) in self.styles.iter().enumerate() {
            let istd = u16::try_from(istd).unwrap_or(ISTD_NIL);
            let Some((s, kind)) = s.as_ref().and_then(|s| Some((s, kind_of(s.stk)?))) else {
                continue;
            };
            // Of the same kind, and not round in circles.
            let base = Some(s.base).filter(|b| {
                self.get(*b).is_some_and(|b| b.stk == s.stk)
                    && self.chain(*b).count() < MAX_STYLE_DEPTH
            });
            let given = base.map_or_else(RunProps::default, |b| self.together(b, fonts));
            let mut chp = Chp::default();
            apply_chp(&s.chpx, &mut chp, &given, fonts);
            let mut pap = Pap::default();
            apply_pap(&s.papx, &mut pap);
            if pap.ilfo.is_some() || pap.ilvl.is_some() {
                let (ilfo, ilvl) = self.list(istd);
                let level = lists.level(ilfo.unwrap_or(0), ilvl.unwrap_or(0));
                pap.props.num = level.map(|l| l.0);
            }
            let other = |istd: u16, own: u16| (istd != own).then(|| id(istd)).flatten();
            out.styles.push(Style {
                based_on: base.and_then(id),
                next: (kind == StyleKind::Paragraph)
                    .then(|| other(s.next, istd))
                    .flatten(),
                linked: (s.link != 0).then(|| other(s.link, istd)).flatten(),
                is_default: is_default(istd, s),
                quick: s.flags & 0x1000 != 0,
                ppr: pap.props,
                rpr: chp.props,
                ui_priority: s.priority.map(u32::from),
                semi_hidden: s.flags & 0x100 != 0,
                unhide_when_used: s.flags & 0x800 != 0,
                hidden: s.flags & 2 != 0,
                auto_redefine: s.flags & 1 != 0,
                custom: s.sti >= 0x0FFE,
                ..Style::new(&s.id, &s.name, kind)
            });
        }
        out
    }
}

fn kind_of(stk: u8) -> Option<StyleKind> {
    Some(match stk {
        1 => StyleKind::Paragraph,
        2 => StyleKind::Character,
        3 => StyleKind::Table,
        4 => StyleKind::Numbering,
        _ => return None,
    })
}

/// Normal, Default Paragraph Font, Table Normal, No List.
fn is_default(istd: u16, s: &StyleRaw) -> bool {
    match s.stk {
        1 => istd == 0,
        2 => s.sti == 65,
        3 => s.sti == 105,
        _ => s.sti == 107,
    }
}

/// `heading 1` → `Heading1`, as word processors make the ids of styles.
fn style_id(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_alphanumeric()) {
        if word == "toc" {
            out.push_str("TOC");
            continue;
        }
        let mut chars = word.chars();
        out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
        out.push_str(chars.as_str());
    }
    out
}

/// §2.9.258 STD.
fn parse_std(s: &[u8], cb_base: usize) -> Result<StyleRaw> {
    let kind = u16_at(s, 2)?;
    let sizes = u16_at(s, 4)?;
    // xstzName after StdfBase (+ StdfPost2000)
    let cch = u16_at(s, cb_base)? as usize;
    let name: Vec<u16> = (slice(s, cb_base + 2, cch * 2)?.chunks_exact(2))
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let name = String::from_utf16_lossy(&name);
    let mut pos = cb_base + 2 + cch * 2 + 2;
    let mut upx = Vec::new();
    for _ in 0..sizes & 0x000F {
        let cb = u16_at(s, pos)? as usize;
        pos += 2;
        upx.push(slice(s, pos, cb)?.to_vec());
        pos += cb + (cb & 1);
    }
    let more = cb_base >= 18;
    let mut raw = StyleRaw {
        sti: u16_at(s, 0)? & 0x0FFF,
        stk: (kind & 0x000F) as u8,
        base: kind >> 4,
        next: sizes >> 4,
        flags: u16_at(s, 8).unwrap_or(0),
        link: u16_at(s, 10).ok().filter(|_| more).unwrap_or(0) & 0x0FFF,
        priority: u16_at(s, 16).ok().filter(|_| more).map(|v| v >> 4),
        // Its other names follow after commas.
        name: name.split(',').next().unwrap_or_default().trim().to_owned(),
        ..StyleRaw::default()
    };
    let mut upx = upx.into_iter();
    let mut take = || upx.next().unwrap_or_default();
    // §2.9.? UpxPapx: istd, then the sprms
    let papx = |p: Vec<u8>| p.get(2..).unwrap_or_default().to_vec();
    match raw.stk {
        1 => (raw.papx, raw.chpx) = (papx(take()), take()),
        2 => raw.chpx = take(),
        3 => (raw.tapx, raw.papx, raw.chpx) = (take(), papx(take()), take()),
        4 => raw.papx = papx(take()),
        _ => {}
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(style_id("heading 1"), "Heading1");
        assert_eq!(style_id("toc 2"), "TOC2");
        assert_eq!(style_id("List Paragraph"), "ListParagraph");
        assert_eq!(style_id("Tiêu đề-nhỏ"), "TiêuĐềNhỏ");
    }
}
