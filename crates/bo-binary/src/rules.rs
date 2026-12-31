//! Conditional formats and rules for what may be typed ([MS-XLS] CondFmt, CF, CF12, CFEx, Dv;
//! [MS-XLSB] BrtBeginConditionalFormatting, BrtBeginCFRule, BrtDVal, BrtDXF).

use crate::bytes::{f64_at, i32_at, slice, u16_at, u32_at, u8_at, utf16};
use crate::look::{
    edge, font_scheme, pattern_name, protection, rgb, tint, twips, underline, vertical_position,
    Align,
};
use crate::xls_formula::{formula_to_text_with, Dialect, FormulaCtx};
use crate::Result;
use bo_model::sheet::{
    Border, CellRange, CfRule, Cfvo, ColorScale, ConditionalFormat, DataBar, DataValidation, Dxf,
    Fill, Font, IconSet, NumFmt, PatternFill, SheetColor,
};

/// Most rules, and most formats of rules, taken from a workbook.
pub(crate) const MAX_RULES: usize = 65_536;
pub(crate) const MAX_DXFS: usize = 4096;

/// [MS-XLS] CF `cp`, [MS-XLSB] CFOper; 1 is the first.
const OPERATORS: [&str; 8] = [
    "between",
    "notBetween",
    "equal",
    "notEqual",
    "greaterThan",
    "lessThan",
    "greaterThanOrEqual",
    "lessThanOrEqual",
];

/// [MS-XLSB] KPISets.
pub(crate) const ICONS: [&str; 17] = [
    "3Arrows",
    "3ArrowsGray",
    "3Flags",
    "3TrafficLights1",
    "3TrafficLights2",
    "3Signs",
    "3Symbols",
    "3Symbols2",
    "4Arrows",
    "4ArrowsGray",
    "4RedToBlack",
    "4Rating",
    "4TrafficLights",
    "5Arrows",
    "5ArrowsGray",
    "5Rating",
    "5Quarters",
];

pub(crate) fn operator(n: u32) -> Option<String> {
    let at = n.checked_sub(1)? as usize;
    OPERATORS.get(at).map(|o| (*o).to_owned())
}

pub(crate) fn icon_set(n: u32) -> Option<String> {
    // The first set is not the one meant when nothing is said.
    let name = ICONS.get(n as usize)?;
    (*name != "3TrafficLights1").then(|| (*name).to_owned())
}

/// The formula of a rule for the cell `base`.
pub(crate) fn formula(
    dialect: Dialect,
    rgce: &[u8],
    rgcb: &[u8],
    ctx: &FormulaCtx,
    base: (u32, u32),
) -> Option<String> {
    if rgce.is_empty() {
        return None;
    }
    formula_to_text_with(dialect, rgce, rgcb, ctx, base).ok()
}

/// XFPropColor: 8 bytes, the same as BrtColor.
pub(crate) fn prop_color(d: &[u8]) -> Option<SheetColor> {
    let index = u32::from(u8_at(d, 1).ok()?);
    let mut c = match u8_at(d, 0).ok()? >> 1 {
        0 => SheetColor {
            auto: true,
            ..SheetColor::default()
        },
        1 => SheetColor {
            indexed: Some(index),
            ..SheetColor::default()
        },
        2 => rgb(u8_at(d, 4).ok()?, u8_at(d, 5).ok()?, u8_at(d, 6).ok()?),
        _ => SheetColor {
            theme: Some(index).filter(|t| *t < 12),
            ..SheetColor::default()
        },
    };
    c.tint = tint(crate::bytes::i16_at(d, 2).ok()?);
    Some(c)
}

/// XFProps (the body of BrtDXF): reserved, a count, then kind, size and value of each property.
pub(crate) fn dxf_of_props(d: &[u8], off: usize) -> Dxf {
    let mut font = Font::default();
    let mut border = Border::default();
    let mut align = Align {
        vertical: 2,
        ..Align::default()
    };
    let mut fill = PatternFill::default();
    let (mut locked, mut hidden) = (None, None);
    let mut out = Dxf::default();
    let mut number = NumFmt::default();
    let count = u16_at(d, off + 2).unwrap_or(0);
    let mut at = off + 4;
    for _ in 0..count.min(64) {
        let (Ok(kind), Ok(cb)) = (u16_at(d, at), u16_at(d, at + 2)) else {
            break;
        };
        let Some(len) = usize::from(cb).checked_sub(4) else {
            break;
        };
        let Ok(v) = slice(d, at + 4, len) else {
            break;
        };
        at += 4 + len;
        let byte = u32::from(v.first().copied().unwrap_or(0));
        let word = u16_at(v, 0).unwrap_or(0);
        let line = || edge(u16_at(v, 8).unwrap_or(0).into(), prop_color(v));
        let text = || {
            let cch = usize::from(word) * 2;
            slice(v, 2, cch).map(utf16).ok()
        };
        match kind {
            0x00 => fill.pattern = pattern_name(byte),
            0x01 => fill.fg = prop_color(v).filter(|c| !c.auto),
            0x02 => fill.bg = prop_color(v).filter(|c| !c.auto),
            0x05 => font.color = prop_color(v).filter(|c| !c.auto),
            0x06 => border.top = line(),
            0x07 => border.bottom = line(),
            0x08 => border.left = line(),
            0x09 => border.right = line(),
            0x0A => border.diagonal = line(),
            0x0D => border.diagonal_up = byte != 0,
            0x0E => border.diagonal_down = byte != 0,
            0x0F => align.horizontal = byte,
            0x10 => align.vertical = byte,
            0x11 => align.rotation = byte,
            0x12 => align.indent = u32::from(word).min(250),
            0x13 => align.reading_order = byte,
            0x14 => align.wrap = byte != 0,
            0x15 => align.justify_last = byte != 0,
            0x16 => align.shrink = byte != 0,
            0x18 => font.name = text(),
            0x19 => font.bold = word >= 600,
            0x1A => font.underline = underline(byte as u8),
            0x1B => font.vert_align = vertical_position(word),
            0x1C => font.italic = byte != 0,
            0x1D => font.strike = byte != 0,
            0x1E => font.outline = byte != 0,
            0x1F => font.shadow = byte != 0,
            0x20 => font.condense = byte != 0,
            0x21 => font.extend = byte != 0,
            0x22 => font.charset = Some(byte),
            0x23 => font.family = Some(byte),
            0x24 => font.size = twips(word),
            0x25 => font.scheme = font_scheme(byte as u8),
            0x26 => number.code = text().unwrap_or_default(),
            0x29 => number.id = word.into(),
            0x2B => locked = Some(byte != 0),
            0x2C => hidden = Some(byte != 0),
            _ => {}
        }
    }
    out.font = (font != Font::default()).then_some(font);
    out.border = (border != Border::default()).then_some(border);
    out.fill = (fill != PatternFill::default()).then_some(Fill::Pattern(fill));
    out.alignment = align.build();
    out.protection = protection(locked.unwrap_or(true), hidden.unwrap_or(false));
    out.num_fmt = (!number.code.is_empty()).then_some(number);
    out
}

/// The parts of a DXFN of a `.xls` (what differs from the cell): its size and the format.
/// Colours outside the palette come from `ext`, the ones of XFExt.
pub(crate) fn dxfn(d: &[u8], off: usize, len: Option<usize>) -> Result<(usize, Dxf)> {
    let flags = u32_at(d, off)?;
    let more = u16_at(d, off + 4)?;
    let set = |bit: u32| flags & (1 << bit) == 0;
    let has = |bit: u32| flags & (1 << bit) != 0;
    let mut at = off + 6;
    let mut out = Dxf::default();
    let indexed = |i: u32| {
        (i <= 64).then(|| SheetColor {
            indexed: Some(i),
            ..SheetColor::default()
        })
    };
    if has(25) {
        if more & 1 != 0 {
            let cb = usize::from(u16_at(d, at)?);
            let (code, _) = crate::xls::xl_unicode_string(d, at + 2)?;
            out.num_fmt = Some(NumFmt { id: 164, code });
            at += cb.max(2);
        } else {
            let id = u8_at(d, at + 1)?;
            let code = crate::sheet::builtin_format(id.into()).unwrap_or("General");
            out.num_fmt = Some(NumFmt {
                id: id.into(),
                code: code.to_owned(),
            });
            at += 2;
        }
    }
    if has(26) {
        let f = slice(d, at, 118)?;
        let style = u32_at(f, 68)?;
        let off = |at: usize| u32_at(f, at).unwrap_or(1) != 0;
        let ninch = u32_at(f, 88)?;
        let name = crate::xls::short_xl_unicode_string(f, 0).unwrap_or_default();
        let font = Font {
            name: Some(name).filter(|n| !n.is_empty()),
            size: u16::try_from(u32_at(f, 64)?).ok().and_then(twips),
            bold: !off(100) && u16_at(f, 72)? >= 600,
            italic: ninch & 0x02 == 0 && style & 0x02 != 0,
            strike: ninch & 0x80 == 0 && style & 0x80 != 0,
            vert_align: vertical_position(u16_at(f, 74)?).filter(|_| !off(92)),
            underline: underline(u8_at(f, 76)?).filter(|_| !off(96)),
            color: u32_at(f, 80).ok().and_then(indexed),
            ..Font::default()
        };
        out.font = (font != Font::default()).then_some(font);
        at += 118;
    }
    if has(27) {
        let a = slice(d, at, 8)?;
        let kept = |bit: u32, v: u32, usual: u32| if set(bit) { v } else { usual };
        out.alignment = Align {
            horizontal: kept(0, (a[0] & 7).into(), 0),
            wrap: set(2) && a[0] & 8 != 0,
            vertical: kept(1, (a[0] >> 4 & 7).into(), 2),
            justify_last: set(4) && a[0] & 0x80 != 0,
            rotation: kept(3, a[1].into(), 0),
            indent: kept(5, (a[2] & 0xF).into(), 0),
            shrink: set(6) && a[2] & 0x10 != 0,
            reading_order: kept(31, (a[2] >> 6).into(), 0),
        }
        .build();
        at += 8;
    }
    if has(28) {
        let lines = u16_at(d, at)?;
        let sides = u32::from(u16_at(d, at + 2)?);
        let rest = u32_at(d, at + 4)?;
        let line = |bit: u32, dg: u32, icv: u32| {
            let style = if set(bit) { dg & 0xF } else { 0 };
            edge(style, indexed(icv & 0x7F))
        };
        let lines = u32::from(lines);
        let border = Border {
            left: line(10, lines, sides),
            right: line(11, lines >> 4, sides >> 7),
            top: line(12, lines >> 8, rest),
            bottom: line(13, lines >> 12, rest >> 7),
            ..Border::default()
        };
        out.border = (border != Border::default()).then_some(border);
        at += 8;
    }
    if has(29) {
        let fls = u32::from(u16_at(d, at)?) >> 10;
        let icv = u32::from(u16_at(d, at + 2)?);
        let fill = PatternFill {
            pattern: set(16).then(|| pattern_name(fls)).flatten(),
            fg: (set(17).then(|| indexed(icv & 0x7F)).flatten()),
            bg: (set(18).then(|| indexed(icv >> 7 & 0x7F)).flatten()),
        };
        out.fill = (fill != PatternFill::default()).then_some(Fill::Pattern(fill));
        at += 4;
    }
    if has(30) {
        let v = u16_at(d, at)?;
        out.protection = protection(!set(8) || v & 1 != 0, set(9) && v & 2 != 0);
        at += 2;
    }
    // In the newer records the colours of XFExt follow.
    if let Some(len) = len {
        let end = off.saturating_add(len);
        let rest = d.get(at..end.min(d.len())).unwrap_or_default();
        // Four reserved fields, then the count.
        for (kind, color) in crate::xls_look::ext_colors(rest, 6) {
            recolor(&mut out, kind, color);
        }
        at = end;
    }
    Ok((at - off, out))
}

/// Puts the colour of an XFExt property in its place.
fn recolor(out: &mut Dxf, kind: u16, color: SheetColor) {
    let mut line = |f: &dyn Fn(&mut Border) -> &mut bo_model::sheet::BorderEdge| {
        if let Some(b) = &mut out.border {
            let e = f(b);
            if e.style.is_some() {
                e.color = Some(color.clone());
            }
        }
    };
    match kind {
        7 => line(&|b| &mut b.top),
        8 => line(&|b| &mut b.bottom),
        9 => line(&|b| &mut b.left),
        10 => line(&|b| &mut b.right),
        4 | 5 => {
            if let Some(Fill::Pattern(p)) = &mut out.fill {
                *(if kind == 4 { &mut p.fg } else { &mut p.bg }) = Some(color);
            }
        }
        13 => out.font.get_or_insert_with(Font::default).color = Some(color),
        _ => {}
    }
}

/// What a rule is, as both formats say it.
#[derive(Debug, Clone, Default)]
pub(crate) struct RuleKind {
    /// 1 a comparison, 2 a formula, 3 colours, 4 bars, 5 the top or bottom, 6 icons.
    pub kind: u32,
    /// Which of the ready-made rules it came from.
    pub template: u32,
    /// Comparison, rank, number of deviations, …
    pub param: u32,
    pub bottom: bool,
    pub percent: bool,
    /// The text of a rule about text.
    pub text: Option<String>,
}

/// CFTextOper.
const TEXT_RULES: [(&str, &str); 4] = [
    ("containsText", "containsText"),
    ("notContainsText", "notContains"),
    ("beginsWith", "beginsWith"),
    ("endsWith", "endsWith"),
];

/// CFTemp, from 15.
const PERIODS: [&str; 10] = [
    "today",
    "tomorrow",
    "yesterday",
    "last7Days",
    "lastMonth",
    "nextMonth",
    "thisWeek",
    "nextWeek",
    "lastWeek",
    "thisMonth",
];

impl RuleKind {
    /// Fills in the kind of `rule` and what belongs to it. A ready-made rule that cannot be
    /// told apart stays the formula it is written as.
    pub fn write(&self, rule: &mut CfRule) {
        let attr = |rule: &mut CfRule, name: &str, value: &str| {
            rule.attrs.push((name.into(), value.into()));
        };
        let kind = match (self.kind, self.template) {
            (1, _) => {
                rule.operator = operator(self.param);
                "cellIs"
            }
            (3, _) => "colorScale",
            (4, _) => "dataBar",
            (6, _) => "iconSet",
            (5, _) | (2, 5) => {
                if self.percent {
                    attr(rule, "percent", "1");
                }
                if self.bottom {
                    attr(rule, "bottom", "1");
                }
                attr(rule, "rank", &self.param.to_string());
                "top10"
            }
            (_, 7) => "uniqueValues",
            (_, 27) => "duplicateValues",
            (_, 8) => match (TEXT_RULES.get(self.param as usize), &self.text) {
                (Some((kind, operator)), Some(text)) => {
                    rule.operator = Some((*operator).into());
                    rule.text = Some(text.clone());
                    kind
                }
                _ => "expression",
            },
            (_, 9) => "containsBlanks",
            (_, 10) => "notContainsBlanks",
            (_, 11) => "containsErrors",
            (_, 12) => "notContainsErrors",
            (_, t @ 15..=24) => {
                attr(rule, "timePeriod", PERIODS[t as usize - 15]);
                "timePeriod"
            }
            (_, t @ (25 | 26 | 29 | 30)) => {
                if t == 26 || t == 30 {
                    attr(rule, "aboveAverage", "0");
                }
                if t >= 29 {
                    attr(rule, "equalAverage", "1");
                }
                if self.param > 0 {
                    attr(rule, "stdDev", &self.param.to_string());
                }
                "aboveAverage"
            }
            _ => "expression",
        };
        // Written out as a formula for programs that do not know the rule.
        if matches!(
            kind,
            "top10" | "uniqueValues" | "duplicateValues" | "aboveAverage"
        ) {
            rule.formulas.clear();
        }
        rule.kind = kind.into();
    }
}

/// The text a formula of a rule about text looks for: its first text in quotes.
fn first_text(formula: &str) -> Option<String> {
    let from = formula.find('"')? + 1;
    let mut out = String::new();
    let mut rest = formula.get(from..)?.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '"' && rest.next_if_eq(&'"').is_none() {
            return Some(out);
        }
        out.push(c);
    }
    None
}

/// CFVO: the kind of a point of a scale and its value.
fn cfvo(kind: u32, number: Option<f64>, formula: Option<String>) -> Cfvo {
    let name = match kind {
        2 => "min",
        3 => "max",
        4 => "percent",
        5 => "percentile",
        7 => "formula",
        _ => "num",
    };
    let val = formula.or_else(|| {
        number
            .filter(|n| kind != 2 && kind != 3 && n.is_finite())
            .map(|n| n.to_string())
    });
    Cfvo {
        kind: name.into(),
        val,
        gte: None,
    }
}

// ---------------------------------------------------------------- .xls

/// The conditional formats and validation of a `.xls` sheet, record by record.
pub(crate) struct XlsRules<'a> {
    pub ctx: &'a FormulaCtx,
    pub dxfs: &'a mut Vec<Dxf>,
    pub palette: &'a [SheetColor],
    /// The formats so far, with the number CFEx names them by.
    formats: Vec<(u16, ConditionalFormat)>,
    /// The last CondFmt or CondFmt12, and how many of its rules are still to come.
    left: u16,
    /// The format the CF12 that follows belongs to, when CFEx says so.
    into: Option<u16>,
    pub validations: Vec<DataValidation>,
    rules: usize,
    /// Something could not be read.
    pub incomplete: bool,
}

/// Cells of a list of Ref8U.
fn ref8_list(d: &[u8], off: usize) -> Result<Vec<CellRange>> {
    let count = usize::from(u16_at(d, off)?);
    (0..count)
        .map(|k| crate::xls_look::ref8(d, off + 2 + 8 * k))
        .collect()
}

pub(crate) fn base_of(sqref: &[CellRange]) -> (u32, u32) {
    sqref.first().map_or((0, 0), |r| (r.first.row, r.first.col))
}

impl<'a> XlsRules<'a> {
    pub fn new(ctx: &'a FormulaCtx, dxfs: &'a mut Vec<Dxf>, palette: &'a [SheetColor]) -> Self {
        XlsRules {
            ctx,
            dxfs,
            palette,
            formats: Vec::new(),
            left: 0,
            into: None,
            validations: Vec::new(),
            rules: 0,
            incomplete: false,
        }
    }

    /// The number of a format of rules; `None` when it changes nothing.
    fn dxf(&mut self, mut dxf: Dxf) -> Option<u32> {
        if dxf == Dxf::default() {
            return None;
        }
        crate::look::palette_in_dxf(&mut dxf, self.palette);
        if self.dxfs.len() >= MAX_DXFS && !self.dxfs.contains(&dxf) {
            self.incomplete = true;
            return None;
        }
        Some(crate::look::intern(self.dxfs, dxf))
    }

    /// CondFmt, or CondFmt12 after its 12 bytes.
    pub fn begin(&mut self, d: &[u8], off: usize) -> Result<()> {
        self.left = 0;
        let sqref = ref8_list(d, off + 12)?;
        let id = u16_at(d, off + 2)? >> 1;
        self.left = u16_at(d, off)?;
        self.formats.push((
            id,
            ConditionalFormat {
                sqref,
                ..ConditionalFormat::default()
            },
        ));
        Ok(())
    }

    fn text(&self, d: &[u8], off: usize, len: usize, base: (u32, u32)) -> Result<Option<String>> {
        Ok(formula(
            Dialect::Biff8,
            slice(d, off, len)?,
            &[],
            self.ctx,
            base,
        ))
    }

    /// Adds a rule to the format being read.
    fn push(&mut self, place: usize, rule: CfRule) {
        self.left = self.left.saturating_sub(1);
        if self.rules >= MAX_RULES {
            self.incomplete = true;
        } else if let Some((_, f)) = self.formats.get_mut(place) {
            self.rules += 1;
            f.rules.push(rule);
        }
    }

    /// CF: a comparison or a formula.
    pub fn cf(&mut self, d: &[u8]) -> Result<()> {
        let Some((_, f)) = self.formats.last().filter(|_| self.left > 0) else {
            return Ok(());
        };
        let base = base_of(&f.sqref);
        let (one, two) = (usize::from(u16_at(d, 2)?), usize::from(u16_at(d, 4)?));
        let (used, dxf) = dxfn(d, 6, None)?;
        let at = 6 + used;
        let mut rule = CfRule {
            // Replaced by CFEx; without it the rules are in order.
            priority: i32::try_from(self.rules).unwrap_or(0) + 1,
            formulas: [
                self.text(d, at, one, base)?,
                self.text(d, at + one, two, base)?,
            ]
            .into_iter()
            .flatten()
            .collect(),
            dxf_id: self.dxf(dxf),
            ..CfRule::default()
        };
        RuleKind {
            kind: u8_at(d, 0)?.into(),
            param: u8_at(d, 1)?.into(),
            template: 1,
            ..RuleKind::default()
        }
        .write(&mut rule);
        self.push(self.formats.len() - 1, rule);
        Ok(())
    }

    /// CF12 (after its 12 bytes): any kind of rule.
    pub fn cf12(&mut self, d: &[u8]) -> Result<()> {
        let place = match self.into.take() {
            Some(id) => self.formats.iter().position(|f| f.0 == id),
            None => self.formats.len().checked_sub(1).filter(|_| self.left > 0),
        };
        let Some(place) = place else {
            self.incomplete = true;
            return Ok(());
        };
        let base = base_of(&self.formats[place].1.sqref);
        let kind = u32::from(u8_at(d, 12)?);
        let (one, two) = (usize::from(u16_at(d, 14)?), usize::from(u16_at(d, 16)?));
        let size = u32_at(d, 18)? as usize;
        let mut at = 22;
        let mut dxf = Dxf::default();
        if size == 0 {
            at += 2;
        } else {
            dxf = dxfn(d, at, Some(size))?.1;
            at = at.saturating_add(size);
        }
        let formulas = [
            self.text(d, at, one, base)?,
            self.text(d, at + one, two, base)?,
        ];
        at += one + two;
        // The formula that says when the rule counts at all.
        at += 2 + usize::from(u16_at(d, at)?);
        let flags = u8_at(d, at)?;
        let template = u32::from(u16_at(d, at + 3)?);
        let params = slice(d, at + 6, 16)?;
        let mut rule = CfRule {
            priority: u16_at(d, at + 1)?.into(),
            stop_if_true: flags & 2 != 0,
            formulas: formulas.into_iter().flatten().collect(),
            dxf_id: self.dxf(dxf),
            ..CfRule::default()
        };
        at += 22;
        let mut what = template_params(kind, template, params, &rule.formulas);
        match kind {
            1 => what.param = u8_at(d, 13)?.into(),
            3 => rule.color_scale = Some(self.color_scale(d, at, base)?),
            4 => rule.data_bar = Some(self.data_bar(d, at, base)?),
            5 => {
                let flags = u8_at(d, at + 3)?;
                what.bottom = flags & 1 == 0;
                what.percent = flags & 2 != 0;
                what.param = u16_at(d, at + 4)?.into();
            }
            6 => rule.icon_set = Some(self.icons(d, at, base)?),
            _ => {}
        }
        what.write(&mut rule);
        self.push(place, rule);
        Ok(())
    }

    /// CFVO in a record: the point and its size.
    fn point(&self, d: &[u8], off: usize, base: (u32, u32)) -> Result<(Cfvo, usize)> {
        let kind = u32::from(u8_at(d, off)?);
        let cce = usize::from(u16_at(d, off + 1)?);
        let text = self.text(d, off + 3, cce, base)?;
        let bare = cce > 0 || kind == 2 || kind == 3;
        let number = if bare {
            None
        } else {
            Some(f64_at(d, off + 3)?)
        };
        let size = 3 + cce + if bare { 0 } else { 8 };
        Ok((cfvo(kind, number, text), size))
    }

    fn color(&self, d: &[u8], off: usize) -> Result<SheetColor> {
        let v = slice(d, off + 4, 4)?;
        let mut c = match u32_at(d, off)? {
            1 => SheetColor {
                indexed: Some(u32_at(v, 0)?),
                ..SheetColor::default()
            },
            3 => SheetColor {
                theme: Some(u32_at(v, 0)?).filter(|t| *t < 12),
                ..SheetColor::default()
            },
            _ => rgb(v[0], v[1], v[2]),
        };
        c.tint = Some(f64_at(d, off + 8)?).filter(|t| *t != 0.0 && t.abs() <= 1.0);
        Ok(crate::look::from_palette(c, self.palette))
    }

    fn color_scale(&self, d: &[u8], off: usize, base: (u32, u32)) -> Result<ColorScale> {
        let (points, colors) = (u8_at(d, off + 3)?.min(3), u8_at(d, off + 4)?.min(3));
        let mut out = ColorScale::default();
        let mut at = off + 6;
        for _ in 0..points {
            let (p, size) = self.point(d, at, base)?;
            out.cfvos.push(p);
            at += size + 8;
        }
        for _ in 0..colors {
            out.colors.push(self.color(d, at + 8)?);
            at += 24;
        }
        Ok(out)
    }

    fn data_bar(&self, d: &[u8], off: usize, base: (u32, u32)) -> Result<DataBar> {
        let (low, size) = self.point(d, off + 22, base)?;
        let (high, _) = self.point(d, off + 22 + size, base)?;
        Ok(data_bar(
            (u8_at(d, off + 4)?.into(), u8_at(d, off + 5)?.into()),
            u8_at(d, off + 3)? & 2 == 0,
            Some(self.color(d, off + 6)?),
            vec![low, high],
        ))
    }

    fn icons(&self, d: &[u8], off: usize, base: (u32, u32)) -> Result<IconSet> {
        let flags = u8_at(d, off + 5)?;
        let mut out = IconSet {
            icon_set: icon_set(u8_at(d, off + 4)?.into()),
            show_value: (flags & 1 != 0).then_some(false),
            reverse: (flags & 4 != 0).then_some(true),
            ..IconSet::default()
        };
        let mut at = off + 6;
        for _ in 0..u8_at(d, off + 3)?.min(5) {
            let (mut p, size) = self.point(d, at, base)?;
            p.gte = (u8_at(d, at + size)? == 0).then_some(false);
            out.cfvos.push(p);
            at += size + 5;
        }
        Ok(out)
    }

    /// CFEx: what an older rule has more: its priority, the ready-made rule, colours.
    pub fn cf_ex(&mut self, d: &[u8]) -> Result<()> {
        // Set: the extension of a CF12, which says everything itself.
        let id = u16_at(d, 16)?;
        if u32_at(d, 12)? != 0 {
            self.into = Some(id);
            return Ok(());
        }
        let index = usize::from(u16_at(d, 18)?);
        let template = u32::from(u8_at(d, 21)?);
        let priority = u16_at(d, 22)?;
        let flags = u8_at(d, 24)?;
        let mut at = 26;
        let mut dxf = None;
        if u8_at(d, 25)? != 0 {
            let size = u32_at(d, at)? as usize;
            at += 4;
            if size == 0 {
                at += 2;
            } else {
                dxf = Some(dxfn(d, at, Some(size))?.1);
                at = at.saturating_add(size);
            }
        }
        let params = slice(d, at + 1, 16).unwrap_or(&[0; 16]);
        let dxf_id = dxf.and_then(|x| self.dxf(x));
        let format = self.formats.iter_mut().find(|f| f.0 == id);
        let Some(rule) = format.and_then(|(_, f)| f.rules.get_mut(index)) else {
            return Ok(());
        };
        rule.priority = priority.into();
        rule.stop_if_true = flags & 2 != 0;
        rule.dxf_id = dxf_id.or(rule.dxf_id);
        if rule.kind == "expression" {
            template_params(2, template, params, &rule.formulas).write(rule);
        }
        Ok(())
    }

    /// Dv: a rule for what may be typed.
    pub fn validation(&mut self, d: &[u8]) -> Result<()> {
        let flags = u32_at(d, 0)?;
        let mut at = 4;
        let mut texts = [None, None, None, None];
        for t in &mut texts {
            let (s, size) = crate::xls::xl_unicode_string(d, at)?;
            at += size;
            *t = Some(s).filter(|s| !s.is_empty() && s != "\0");
        }
        let mut codes = [&[][..], &[][..]];
        for c in &mut codes {
            let cce = usize::from(u16_at(d, at)?);
            *c = slice(d, at + 4, cce)?;
            at += 4 + cce;
        }
        let sqref = ref8_list(d, at)?;
        let base = base_of(&sqref);
        let [mut one, two] = codes.map(|c| formula(Dialect::Biff8, c, &[], self.ctx, base));
        // A list typed into the rule is kept with zeros between its items.
        if flags & 0x80 != 0 {
            one = one.map(|f| f.replace('\0', ","));
        }
        if self.validations.len() < MAX_RULES {
            self.validations
                .push(validation(flags, texts, one, two, sqref));
        }
        Ok(())
    }

    /// The conditional formats of the sheet.
    pub fn finish(self) -> (Vec<ConditionalFormat>, Vec<DataValidation>, bool) {
        let formats = self.formats.into_iter().map(|f| f.1);
        let formats = formats.filter(|f| !f.rules.is_empty() && !f.sqref.is_empty());
        (formats.collect(), self.validations, self.incomplete)
    }
}

/// The values of scales that name the sheet they are on, as formulas of that sheet do not.
pub(crate) fn at_home(formats: &mut [ConditionalFormat], sheet: &str) {
    let quoted = format!("'{}'!", sheet.replace('\'', "''"));
    let bare = format!("{sheet}!");
    for r in formats.iter_mut().flat_map(|f| &mut f.rules) {
        let points = (r.color_scale.iter_mut().flat_map(|c| &mut c.cfvos))
            .chain(r.data_bar.iter_mut().flat_map(|b| &mut b.cfvos))
            .chain(r.icon_set.iter_mut().flat_map(|i| &mut i.cfvos));
        for v in points
            .filter(|p| p.kind == "formula")
            .filter_map(|p| p.val.as_mut())
        {
            for name in [&quoted, &bare] {
                let mut from = 0;
                while let Some(at) = v[from..].find(name.as_str()).map(|k| k + from) {
                    let before = v[..at].chars().next_back();
                    from = at;
                    if before.is_some_and(|c| c.is_alphanumeric() || "_.'!:]".contains(c)) {
                        from += name.len();
                    } else {
                        v.replace_range(at..at + name.len(), "");
                    }
                }
            }
        }
    }
}

/// CFExTemplateParams: 16 bytes that mean something else for each ready-made rule.
fn template_params(kind: u32, template: u32, d: &[u8], formulas: &[String]) -> RuleKind {
    let word = |off| u32::from(u16_at(d, off).unwrap_or(0));
    RuleKind {
        kind,
        template,
        param: match template {
            8 | 25 | 26 | 29 | 30 => word(0),
            5 => word(1),
            _ => 0,
        },
        bottom: template == 5 && word(0) & 1 == 0,
        percent: template == 5 && word(0) & 2 != 0,
        text: formulas.first().and_then(|f| first_text(f)),
    }
}

fn data_bar(
    (shortest, longest): (u32, u32),
    show_value: bool,
    color: Option<SheetColor>,
    cfvos: Vec<Cfvo>,
) -> DataBar {
    DataBar {
        cfvos,
        color,
        min_length: (shortest != 10).then_some(shortest.min(100)),
        max_length: (longest != 90).then_some(longest.min(100)),
        show_value: (!show_value).then_some(false),
        x14: None,
    }
}

/// `texts`: title and text of the prompt come as title of the prompt, title of the error, the
/// prompt, the error.
pub(crate) fn validation(
    flags: u32,
    [prompt_title, error_title, prompt, error]: [Option<String>; 4],
    formula1: Option<String>,
    formula2: Option<String>,
    sqref: Vec<CellRange>,
) -> DataValidation {
    const KINDS: [&str; 8] = [
        "none",
        "whole",
        "decimal",
        "list",
        "date",
        "time",
        "textLength",
        "custom",
    ];
    let bit = |b: u32| flags & (1 << b) != 0;
    let kind = KINDS.get((flags & 0xF) as usize).filter(|k| **k != "none");
    let compares = !matches!(flags & 0xF, 0 | 3 | 7);
    DataValidation {
        sqref,
        kind: kind.map(|k| (*k).to_owned()),
        // The first comparison is the one meant when nothing is said.
        operator: Some((flags >> 20 & 0xF) + 1)
            .filter(|o| compares && *o > 1)
            .and_then(operator),
        allow_blank: bit(8),
        show_input_message: bit(18),
        show_error_message: bit(19),
        show_drop_down: bit(9),
        error_style: match flags >> 4 & 7 {
            1 => Some("warning".into()),
            2 => Some("information".into()),
            _ => None,
        },
        error_title,
        error,
        prompt_title,
        prompt,
        formula1,
        formula2,
        ..DataValidation::default()
    }
}

// ---------------------------------------------------------------- .xlsb

/// CFParsedFormula and its like: length, tokens, length, extra data. The text and the size.
fn parsed(
    d: &[u8],
    off: usize,
    ctx: &FormulaCtx,
    base: (u32, u32),
) -> Result<(Option<String>, usize)> {
    let cce = u32_at(d, off)? as usize;
    let rgce = slice(d, off + 4, cce)?;
    let at = off + 4 + cce;
    let cb = u32_at(d, at)? as usize;
    let rgcb = slice(d, at + 4, cb)?;
    let text = formula(Dialect::Biff12, rgce, rgcb, ctx, base);
    Ok((text, 8 + cce + cb))
}

/// The conditional formats and validation of a `.xlsb` sheet, record by record.
#[derive(Debug, Default)]
pub(crate) struct XlsbRules {
    pub formats: Vec<ConditionalFormat>,
    pub validations: Vec<DataValidation>,
    /// The points and colours that follow belong to the last rule.
    rules: usize,
}

// [MS-XLSB] §2.3 record types.
const BRT_DVAL: u32 = 64;
const BRT_BEGIN_CONDITIONAL_FORMATTING: u32 = 461;
const BRT_BEGIN_CF_RULE: u32 = 463;
const BRT_BEGIN_ICON_SET: u32 = 465;
const BRT_BEGIN_DATA_BAR: u32 = 467;
const BRT_BEGIN_COLOR_SCALE: u32 = 469;
const BRT_CFVO: u32 = 471;
const BRT_COLOR: u32 = 564;
const BRT_CF_RULE_EXT: u32 = 1146;

impl XlsbRules {
    pub fn record(
        &mut self,
        typ: u32,
        d: &[u8],
        ctx: &FormulaCtx,
        palette: &[SheetColor],
        dxfs: usize,
    ) -> Result<()> {
        let sqref_at = |off: usize| -> Result<(Vec<CellRange>, usize)> {
            let count = (u32_at(d, off)? as usize).min(65_536);
            let list: Option<Vec<_>> = (0..count)
                .map(|k| crate::xlsb_look::rfx(d, off + 4 + 16 * k))
                .collect();
            Ok((list.unwrap_or_default(), off + 4 + 16 * count))
        };
        if typ == BRT_BEGIN_CONDITIONAL_FORMATTING {
            self.formats.push(ConditionalFormat {
                sqref: sqref_at(8)?.0,
                pivot: u32_at(d, 4)? != 0,
                ..ConditionalFormat::default()
            });
            return Ok(());
        }
        if typ == BRT_DVAL {
            return self.validation(d, ctx, sqref_at(4)?);
        }
        let Some(format) = self.formats.last_mut() else {
            return Ok(());
        };
        let base = base_of(&format.sqref);
        if typ == BRT_BEGIN_CF_RULE {
            if self.rules < MAX_RULES {
                self.rules += 1;
                format.rules.push(rule(d, ctx, base, dxfs)?);
            }
            return Ok(());
        }
        let Some(rule) = format.rules.last_mut() else {
            return Ok(());
        };
        match typ {
            // §2.4.333: the rule of the same number has more to say (see `xlsb_ext`).
            BRT_CF_RULE_EXT => rule.ext_id = Some(crate::xlsb_ext::guid(d, 4)?),
            BRT_BEGIN_COLOR_SCALE => rule.color_scale = Some(ColorScale::default()),
            BRT_BEGIN_DATA_BAR => {
                rule.data_bar = Some(data_bar(
                    (u8_at(d, 0)?.into(), u8_at(d, 1)?.into()),
                    u8_at(d, 2)? != 0,
                    None,
                    Vec::new(),
                ));
            }
            BRT_BEGIN_ICON_SET => {
                let flags = u16_at(d, 4)?;
                rule.icon_set = Some(IconSet {
                    icon_set: icon_set(u32_at(d, 0)?),
                    show_value: (flags & 2 != 0).then_some(false),
                    reverse: (flags & 4 != 0).then_some(true),
                    ..IconSet::default()
                });
            }
            BRT_CFVO => {
                let text = if u32_at(d, 20)? > 0 {
                    parsed(d, 24, ctx, base)?.0
                } else {
                    None
                };
                let mut p = cfvo(u32_at(d, 0)?, Some(f64_at(d, 4)?), text);
                if let Some(i) = &mut rule.icon_set {
                    p.gte = (u32_at(d, 16)? == 0).then_some(false);
                    i.cfvos.push(p);
                } else if let Some(b) = &mut rule.data_bar {
                    b.cfvos.push(p);
                } else if let Some(c) = &mut rule.color_scale {
                    c.cfvos.push(p);
                }
            }
            BRT_COLOR => {
                let color = prop_color(d).map(|c| crate::look::from_palette(c, palette));
                if let Some(b) = &mut rule.data_bar {
                    b.color = color;
                } else if let Some(c) = &mut rule.color_scale {
                    c.colors.extend(color);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// BrtDVal.
    fn validation(
        &mut self,
        d: &[u8],
        ctx: &FormulaCtx,
        (sqref, mut at): (Vec<CellRange>, usize),
    ) -> Result<()> {
        let mut texts = [None, None, None, None];
        for t in &mut texts {
            let (s, size) = crate::xlsb::wide_string(d, at)?;
            at += size;
            *t = Some(s).filter(|s| !s.is_empty());
        }
        let [error_title, error, prompt_title, prompt] = texts;
        let base = base_of(&sqref);
        let (one, size) = parsed(d, at, ctx, base)?;
        let (two, _) = parsed(d, at + size, ctx, base)?;
        if self.validations.len() < MAX_RULES {
            let texts = [prompt_title, error_title, prompt, error];
            self.validations
                .push(validation(u32_at(d, 0)?, texts, one, two, sqref));
        }
        Ok(())
    }

    pub fn finish(mut self) -> (Vec<ConditionalFormat>, Vec<DataValidation>) {
        self.formats
            .retain(|f| !f.rules.is_empty() && !f.sqref.is_empty());
        self.validations.retain(|v| !v.sqref.is_empty());
        (self.formats, self.validations)
    }
}

/// BrtBeginCFRule.
fn rule(d: &[u8], ctx: &FormulaCtx, base: (u32, u32), dxfs: usize) -> Result<CfRule> {
    let flags = u16_at(d, 28)?;
    let sizes = [u32_at(d, 30)?, u32_at(d, 34)?, u32_at(d, 38)?];
    let (text, used) = crate::xlsb::wide_string(d, 42)?;
    let mut at = 42 + used;
    let mut formulas = Vec::new();
    for _ in sizes.iter().filter(|s| **s > 0) {
        let (f, size) = parsed(d, at, ctx, base)?;
        formulas.extend(f);
        at += size;
    }
    let mut rule = CfRule {
        priority: i32_at(d, 12)?,
        dxf_id: Some(u32_at(d, 8)?).filter(|i| (*i as usize) < dxfs),
        stop_if_true: flags & 2 != 0,
        formulas,
        ..CfRule::default()
    };
    RuleKind {
        kind: u32_at(d, 0)?,
        template: u32_at(d, 4)?,
        param: u32_at(d, 16)?,
        bottom: flags & 8 != 0,
        percent: flags & 16 != 0,
        text: Some(text).filter(|t| !t.is_empty()),
    }
    .write(&mut rule);
    Ok(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_a_rule_looks_for() {
        let find = |f| first_text(f);
        assert_eq!(
            find(r#"NOT(ISERROR(SEARCH("a""b",A1)))"#),
            Some("a\"b".into())
        );
        assert_eq!(find("NOT(ISERROR(SEARCH(C1,A1)))"), None);
        assert_eq!(find(r#"="open"#), None);
    }

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..400)) {
            let ctx = FormulaCtx::default();
            let _ = dxf_of_props(&data, 0);
            let mut dxfs = Vec::new();
            let mut r = XlsRules::new(&ctx, &mut dxfs, &[]);
            let _ = r.begin(&data, 0);
            r.left = 9;
            let _ = r.cf(&data);
            let _ = r.cf12(&data);
            let _ = r.cf_ex(&data);
            let _ = r.validation(&data);
            let _ = r.finish();
            let mut b = XlsbRules::default();
            for typ in [461, 463, 465, 467, 469, 471, 564, 64] {
                let _ = b.record(typ, &data, &ctx, &[], 1);
            }
            let _ = b.finish();
        }
    }
}
