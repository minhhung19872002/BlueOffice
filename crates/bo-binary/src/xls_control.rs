//! Form controls of a `.xls`: what the Obj record of a button, a check box, a list … says
//! ([MS-XLS] §2.4.181), as the control the `.xlsx` writer knows ([MS-XLSX] §2.6.7
//! `CT_FormControlPr`).

use bo_model::sheet::{
    CheckState, FormControl, FormControlKind as Kind, SelType, TextPlace, TextRun,
};

use crate::bytes::{i16_at, latin1, slice, u16_at, utf16};
use crate::xls_formula::{formula_to_text, FormulaCtx};
use crate::Result;

/// Most items a list without a range is read with.
const MAX_ITEMS: usize = 0x7FFF;

/// The kind of control an object is (§2.5.143 FtCmo `ot`); drop-down arrows the program puts
/// there itself (`fUIObj`, those of filters and validation lists) are none.
pub(crate) fn kind(obj: &[u8]) -> Option<Kind> {
    if u16_at(obj, 8).ok()? & 0x0100 != 0 {
        return None;
    }
    Some(match u16_at(obj, 4).ok()? {
        0x07 => Kind::Button,
        0x0B => Kind::CheckBox,
        0x0C => Kind::OptionButton,
        0x0E => Kind::Label,
        0x10 => Kind::Spinner,
        0x11 => Kind::ScrollBar,
        0x12 => Kind::ListBox,
        0x13 => Kind::GroupBox,
        0x14 => Kind::ComboBox,
        _ => return None,
    })
}

/// The control of the Obj record `obj` with its caption; `None` when it is none or damaged.
pub(crate) fn read(
    obj: &[u8],
    text: &[TextRun],
    text_flags: u16,
    ctx: &FormulaCtx,
) -> Option<FormControl> {
    let kind = kind(obj)?;
    let font = text.iter().find_map(|r| r.font.as_ref());
    let mut c = FormControl {
        kind,
        name: format!("{} {}", kind.object_type()?, u16_at(obj, 6).ok()?),
        text: text.iter().map(|r| r.text.as_str()).collect(),
        // TxO hAlignment and vAlignment
        text_h: place(text_flags >> 1 & 7),
        text_v: place(text_flags >> 4 & 7),
        text_font: font.and_then(|f| f.name.clone()),
        text_size: font.and_then(|f| f.size).map(|s| (s * 20.0).round() as u32),
        // fPrint
        print: u16_at(obj, 8).ok()? & 0x10 != 0,
        ..FormControl::default()
    };
    parts(obj, &mut c, ctx).ok()?;
    Some(c)
}

/// 1: left or top, 2: middle, 3: right or bottom.
fn place(v: u16) -> TextPlace {
    match v {
        2 => TextPlace::Middle,
        3 => TextPlace::End,
        _ => TextPlace::Start,
    }
}

/// The structures after FtCmo, each with its type and its size in front.
fn parts(obj: &[u8], c: &mut FormControl, ctx: &FormulaCtx) -> Result<()> {
    let mut at = 22;
    while at + 4 <= obj.len() {
        let ft = u16_at(obj, at)?;
        // §2.5.147: the size FtLbsData gives is not that of the record; it is the last one.
        if ft == 0x13 {
            return list(slice(obj, at + 2, obj.len() - at - 2)?, c, ctx);
        }
        let size = usize::from(u16_at(obj, at + 2)?);
        let d = slice(obj, at + 4, size)?;
        at += 4 + size;
        match ft {
            0x00 => break,
            // §2.5.148 FtMacro: a macro of this workbook
            0x04 => c.macro_name = formula(d, ctx),
            // §2.5.154 FtSbs
            0x0C => {
                // Lists have the state of their own scroll bar here.
                if matches!(c.kind, Kind::ScrollBar | Kind::Spinner) {
                    c.val = i16_at(d, 4)?.into();
                    c.min = i16_at(d, 6)?.into();
                    c.max = i16_at(d, 8)?.into();
                    c.inc = i16_at(d, 10)?.into();
                }
                if c.kind == Kind::ScrollBar {
                    c.page = i16_at(d, 12)?.into();
                }
                c.horiz = c.kind == Kind::ScrollBar && u16_at(d, 14)? != 0;
                c.no_three_d = u16_at(d, 18)? & 8 != 0;
            }
            // §2.5.189 ObjLinkFmla
            0x0E | 0x14 => c.link = formula(d, ctx),
            // §2.5.145 FtGboData
            0x0F => c.no_three_d = u16_at(d, 4)? & 1 != 0,
            // §2.5.153 FtRboData
            0x11 => c.first_button = u16_at(d, 2)? != 0,
            // §2.5.141 FtCblsData
            0x12 => {
                c.checked = match u16_at(d, 0)? {
                    0 => CheckState::Unchecked,
                    2 => CheckState::Mixed,
                    _ => CheckState::Checked,
                };
                c.no_three_d = u16_at(d, 6)? & 1 != 0;
            }
            _ => {}
        }
    }
    Ok(())
}

/// §2.5.198.22 ObjectParsedFormula: one cell, range or name.
fn formula(d: &[u8], ctx: &FormulaCtx) -> Option<String> {
    let len = usize::from(u16_at(d, 0).ok()? & 0x7FFF);
    let rgce = slice(d, 6, len).ok()?;
    let text = formula_to_text(rgce, &[], ctx, (0, 0)).ok()?;
    (!text.is_empty() && !text.contains("#REF!")).then_some(text)
}

/// §2.5.147 FtLbsData from its `cbFContinued` on.
fn list(d: &[u8], c: &mut FormControl, ctx: &FormulaCtx) -> Result<()> {
    if u16_at(d, 0)? == 0 {
        return Ok(());
    }
    let size = usize::from(u16_at(d, 2)?);
    c.input_range = formula(slice(d, 4, size)?, ctx);
    let mut at = 4 + size;
    let lines = usize::from(u16_at(d, at)?).min(MAX_ITEMS);
    c.sel = u16_at(d, at + 2)?.into();
    let flags = u16_at(d, at + 4)?;
    c.no_three_d = flags & 8 != 0;
    c.sel_type = match flags >> 4 & 3 {
        1 => SelType::Multi,
        2 => SelType::Extend,
        _ => SelType::Single,
    };
    at += 8;
    if c.kind == Kind::ComboBox {
        // §2.5.171 LbsDropData
        c.drop_lines = u16_at(d, at + 2)?.into();
        let (_, size) = string(d, at + 6)?;
        at += 6 + size + size % 2;
    }
    // fValidPlex: the items are here.
    if flags & 2 != 0 {
        for _ in 0..lines {
            let (item, size) = string(d, at)?;
            c.items.push(item);
            at += size;
        }
    }
    if c.sel_type != SelType::Single {
        let chosen = slice(d, at, lines)?.iter().zip(1..);
        c.multi_sel = chosen.filter(|(on, _)| **on != 0).map(|(_, n)| n).collect();
    }
    Ok(())
}

/// §2.5.294 XLUnicodeString and its size.
fn string(d: &[u8], at: usize) -> Result<(String, usize)> {
    let cch = usize::from(u16_at(d, at)?);
    if cch == 0 {
        // Without characters the flags may be missing.
        return Ok((String::new(), 3.min(d.len().saturating_sub(at))));
    }
    if slice(d, at + 2, 1)?[0] & 1 != 0 {
        return Ok((utf16(slice(d, at + 3, 2 * cch)?), 3 + 2 * cch));
    }
    Ok((latin1(slice(d, at + 3, cch)?), 3 + cch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(ot: u16, flags: u16, rest: &[&[u8]]) -> Vec<u8> {
        let mut d = Vec::new();
        for v in [0x15, 0x12, ot, 7, flags, 0, 0, 0, 0, 0, 0] {
            d.extend(u16::to_le_bytes(v));
        }
        d.extend(rest.concat());
        d
    }

    /// PtgRef $H$2 in an ObjFmla.
    const LINK: [u8; 14] = [0x0C, 0, 5, 0, 0, 0, 0, 0, 0x24, 1, 0, 7, 0, 0];

    #[test]
    fn a_list_with_its_own_items_and_choice() {
        let list = [
            &[0x13, 0, 0xEE, 0x1F, 0, 0, 3, 0, 1, 0, 0x12, 0, 0, 0][..],
            &[1, 0, 0, b'a', 2, 0, 1, 0xD2, 1, b'b', 0, 1, 0, 0, b'c'],
            &[1, 0, 1],
        ]
        .concat();
        let d = obj(0x12, 0x11, &[&[0x0E, 0], &LINK, &list]);
        let c = read(&d, &[], 0, &FormulaCtx::default()).unwrap();
        assert_eq!(c.kind, Kind::ListBox);
        assert_eq!(c.link.as_deref(), Some("$H$2"));
        assert_eq!(c.items, ["a", "ǒb", "c"]);
        assert_eq!((c.sel, c.sel_type), (1, SelType::Multi));
        assert_eq!(c.multi_sel, [1, 3]);
        assert!(c.print);
    }

    #[test]
    fn arrows_of_filters_are_no_controls_and_cut_records_are_refused() {
        let ctx = FormulaCtx::default();
        assert!(read(&obj(0x14, 0x2101, &[]), &[], 0, &ctx).is_none());
        let d = obj(0x0B, 0x11, &[&[0x12, 0, 8, 0, 2, 0, 0, 0, 0, 0, 1, 0]]);
        let c = read(&d, &[], 0x22, &ctx).unwrap();
        assert_eq!((c.checked, c.no_three_d), (CheckState::Mixed, true));
        assert_eq!((c.text_h, c.text_v), (TextPlace::Start, TextPlace::Middle));
        assert!(read(&d[..d.len() - 2], &[], 0, &ctx).is_none());
    }
}
