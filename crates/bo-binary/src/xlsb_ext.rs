//! What a sheet of a `.xlsb` has in records of later versions ([MS-XLSB] §2.1.6 future
//! records): sparklines, and the conditional formats and validation an `.xlsx` keeps in the
//! `extLst` of the sheet ([MS-XLSX] §2.6 `x14:sparklineGroups`, `x14:conditionalFormattings`,
//! `x14:dataValidations`).

use std::fmt::Write as _;

use bo_model::sheet::{
    CellRange, CfIcon, CfRule, Cfvo, ColorScale, ConditionalFormat, DataBar, DataBarX14,
    DataValidation, Dxf, IconSet, RawXml, SheetColor, Sparkline, SparklineAxis, SparklineEmpty,
    SparklineGroup, SparklineType, Worksheet,
};

use crate::bytes::{f64_at, i32_at, slice, u16_at, u32_at, u8_at};
use crate::rules::{
    base_of, dxf_of_props, formula, prop_color, validation, RuleKind, ICONS, MAX_RULES,
};
use crate::xls_formula::{Dialect, FormulaCtx};
use crate::xlsb::wide_string;
use crate::{malformed, Result};

/// A colour of a data bar that a later record brings.
type BarColor = fn(&mut DataBarX14) -> &mut Option<SheetColor>;

/// Sparklines of one sheet.
const MAX_SPARKLINES: usize = 1_000_000;

/// §2.5.61 FRTHeader: the ranges and formulas of a future record, and where it goes on.
#[derive(Debug, Default)]
struct Header<'a> {
    ranges: Vec<CellRange>,
    formulas: Vec<(&'a [u8], &'a [u8])>,
    size: usize,
}

impl<'a> Header<'a> {
    fn read(d: &'a [u8]) -> Result<Header<'a>> {
        let flags = u32_at(d, 0)?;
        let mut h = Header::default();
        let mut at = 4;
        if flags & 1 != 0 {
            // FRTRefs: flags and a range each.
            let count = u32_at(d, at)? as usize;
            at = count
                .checked_mul(20)
                .and_then(|n| n.checked_add(at + 4))
                .filter(|n| *n <= d.len())
                .ok_or_else(|| malformed("ranges of a future record"))?;
        }
        if flags & 2 != 0 {
            let count = u32_at(d, at)?;
            at += 4;
            for _ in 0..count {
                let n = u32_at(d, at + 4)? as usize;
                at += 8;
                for _ in 0..n {
                    slice(d, at, 16)?;
                    h.ranges.extend(crate::xlsb_look::rfx(d, at));
                    at += 16;
                }
            }
        }
        if flags & 4 != 0 {
            let count = u32_at(d, at)?;
            at += 4;
            for _ in 0..count {
                let (cce, cb) = (u32_at(d, at + 4)? as usize, u32_at(d, at + 8)? as usize);
                let rgce = slice(d, at + 12, cce)?;
                let rgcb = slice(d, at + 12 + cce, cb)?;
                h.formulas.push((rgce, rgcb));
                at += 12 + cce + cb;
            }
        }
        if flags & 8 != 0 {
            at += 2 + 2 * usize::from(u16_at(d, at)?);
        }
        h.size = at;
        Ok(h)
    }

    /// The formula number `k`, written for the cell `base`.
    fn text(&self, k: usize, ctx: &FormulaCtx, base: (u32, u32)) -> Option<String> {
        let (rgce, rgcb) = self.formulas.get(k)?;
        formula(Dialect::Biff12, rgce, rgcb, ctx, base)
    }
}

/// A GUID (MS-DTYP §2.3.4) as attributes write it.
pub(crate) fn guid(d: &[u8], off: usize) -> Result<String> {
    let b = slice(d, off, 16)?;
    let mut tail = String::new();
    for x in &b[10..] {
        let _ = write!(tail, "{x:02X}");
    }
    Ok(format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{tail}}}",
        u32_at(b, 0)?,
        u16_at(b, 4)?,
        u16_at(b, 6)?,
        b[8],
        b[9]
    ))
}

/// §2.5.87 KPISets14; 0xFFFFFFFF: none.
fn icons_of(n: u32) -> &'static str {
    const NEWER: [&str; 3] = ["3Stars", "3Triangles", "5Boxes"];
    let n = n as usize;
    (ICONS.get(n).copied())
        .or_else(|| NEWER.get(n.checked_sub(ICONS.len())?).copied())
        .unwrap_or("NoIcons")
}

/// The later records of one sheet, one by one.
#[derive(Debug, Default)]
pub(crate) struct Later {
    groups: Vec<SparklineGroup>,
    sparklines: usize,
    formats: Vec<ConditionalFormat>,
    rules: usize,
    /// The rule only adds to one of the older records.
    adds: bool,
    /// The colours of a data bar still to come, in their order (§2.4.44).
    colors: Vec<BarColor>,
    validations: Vec<DataValidation>,
}

impl Later {
    pub(crate) fn record(
        &mut self,
        typ: u32,
        d: &[u8],
        ctx: &FormulaCtx,
        palette: &[SheetColor],
    ) -> Result<()> {
        let color = |off: usize| -> Result<Option<SheetColor>> {
            let c = prop_color(slice(d, off, 8)?);
            Ok(c.map(|c| crate::look::from_palette(c, palette)))
        };
        match typ {
            1041 => self.group(d, ctx, &color),
            1043 => self.sparkline(d, ctx),
            1053 => self.validation(d, ctx),
            // §2.4.35 BrtBeginConditionalFormatting14
            1046 => {
                let h = Header::read(d)?;
                self.formats.push(ConditionalFormat {
                    pivot: u32_at(d, h.size + 4)? != 0,
                    sqref: h.ranges,
                    rules: Vec::new(),
                    ext: true,
                });
                Ok(())
            }
            1048 => self.rule(d, ctx),
            507 | 1050..=1052 | 1055 | 1112 | 1157 => self.detail(typ, d, ctx, palette, &color),
            _ => Ok(()),
        }
    }

    /// §2.4.225 BrtBeginSparklineGroup.
    fn group(
        &mut self,
        d: &[u8],
        ctx: &FormulaCtx,
        color: &dyn Fn(usize) -> Result<Option<SheetColor>>,
    ) -> Result<()> {
        let h = Header::read(d)?;
        let at = h.size;
        let flags = u16_at(d, at)?;
        let bit = |k: u32| flags >> k & 1 != 0;
        let axis = |own: bool, group: bool| match (own, group) {
            (true, _) => SparklineAxis::Individual,
            (_, true) => SparklineAxis::Group,
            _ => SparklineAxis::Custom,
        };
        let (max_axis, min_axis) = (axis(bit(11), bit(13)), axis(bit(12), bit(14)));
        let mut colors = [const { None }; 8];
        for (k, c) in colors.iter_mut().enumerate() {
            *c = color(at + 2 + 8 * k)?;
        }
        let number = |k: usize| f64_at(d, at + 66 + 8 * k);
        let [series, negative, axis_color, markers, first, last, high, low] = colors;
        let weight = number(2)?;
        self.groups.push(SparklineGroup {
            kind: match u32_at(d, at + 90)? {
                1 => SparklineType::Column,
                2 => SparklineType::Stacked,
                _ => SparklineType::Line,
            },
            empty_as: match flags >> 1 & 3 {
                1 => SparklineEmpty::Gap,
                2 => SparklineEmpty::Span,
                _ => SparklineEmpty::Zero,
            },
            markers: bit(3),
            high: bit(4),
            low: bit(5),
            first: bit(6),
            last: bit(7),
            negative: bit(8),
            display_x_axis: bit(9),
            display_hidden: bit(10),
            right_to_left: bit(15),
            manual_max: (max_axis == SparklineAxis::Custom)
                .then(|| number(0))
                .transpose()?,
            manual_min: (min_axis == SparklineAxis::Custom)
                .then(|| number(1))
                .transpose()?,
            max_axis,
            min_axis,
            line_weight: Some(weight).filter(|w| (*w - 0.75).abs() > 1e-9 && w.is_finite()),
            date_axis: bit(0),
            date_range: h.text(0, ctx, (0, 0)),
            colors: bo_model::sheet::SparklineColors {
                series,
                negative,
                axis: axis_color,
                markers,
                first,
                last,
                high,
                low,
            },
            ..SparklineGroup::default()
        });
        Ok(())
    }

    /// §2.4.812 BrtSparkline.
    fn sparkline(&mut self, d: &[u8], ctx: &FormulaCtx) -> Result<()> {
        let h = Header::read(d)?;
        let place = h.ranges.first();
        let place = place.ok_or_else(|| malformed("a sparkline without a cell"))?;
        let group = self.groups.last_mut();
        let group = group.ok_or_else(|| malformed("a sparkline without a group"))?;
        self.sparklines += 1;
        if self.sparklines > MAX_SPARKLINES {
            return Err(malformed("too many sparklines"));
        }
        group.sparklines.push(Sparkline {
            formula: h.text(0, ctx, (0, 0)),
            location: place.first,
        });
        Ok(())
    }

    /// §2.4.357 BrtDVal14.
    fn validation(&mut self, d: &[u8], ctx: &FormulaCtx) -> Result<()> {
        let h = Header::read(d)?;
        let flags = u32_at(d, h.size)?;
        let mut at = h.size + 4;
        let mut texts = [None, None, None, None];
        for t in &mut texts {
            let (s, used) = wide_string(d, at)?;
            at += used;
            *t = Some(s).filter(|s| !s.is_empty());
        }
        let [error_title, error, prompt_title, prompt] = texts;
        let base = base_of(&h.ranges);
        // Whether there is a first formula, a second one.
        let first = usize::from(flags >> 24 & 1 != 0);
        let one = (first == 1).then(|| h.text(0, ctx, base)).flatten();
        let two = (flags >> 25 & 1 != 0).then(|| h.text(first, ctx, base));
        if self.validations.len() < MAX_RULES && !h.ranges.is_empty() {
            let texts = [prompt_title, error_title, prompt, error];
            let mut rule = validation(flags, texts, one, two.flatten(), h.ranges);
            rule.ext = true;
            self.validations.push(rule);
        }
        Ok(())
    }

    /// §2.4.24 BrtBeginCFRule14.
    fn rule(&mut self, d: &[u8], ctx: &FormulaCtx) -> Result<()> {
        let h = Header::read(d)?;
        let d = d.get(h.size..).unwrap_or_default();
        let format = self.formats.last_mut();
        let format = format.ok_or_else(|| malformed("a rule without cells"))?;
        self.rules += 1;
        if self.rules > MAX_RULES {
            return Err(malformed("too many rules"));
        }
        let base = base_of(&format.sqref);
        let flags = u16_at(d, 28)?;
        let priority = i32_at(d, 12)?;
        let text = wide_string(d, 66).map(|t| t.0).unwrap_or_default();
        self.adds = priority < 0;
        self.colors.clear();
        let mut rule = CfRule {
            priority: priority.max(1),
            stop_if_true: flags & 2 != 0,
            formulas: (0..h.formulas.len())
                .filter_map(|k| h.text(k, ctx, base))
                .collect(),
            ext_id: (u32_at(d, 62)? != 0).then(|| guid(d, 46)).transpose()?,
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
        format.rules.push(rule);
        Ok(())
    }

    /// The records between the beginning and the end of a rule.
    fn detail(
        &mut self,
        typ: u32,
        d: &[u8],
        ctx: &FormulaCtx,
        palette: &[SheetColor],
        color: &dyn Fn(usize) -> Result<Option<SheetColor>>,
    ) -> Result<()> {
        let Some(format) = self.formats.last_mut() else {
            return Ok(());
        };
        let base = base_of(&format.sqref);
        let Some(rule) = format.rules.last_mut() else {
            return Ok(());
        };
        let bar = rule.data_bar.as_mut().and_then(|b| b.x14.as_mut());
        match typ {
            // BrtDXF: the format of the rule, kept as the element is. Among the later records it
            // has their header of four bytes in front.
            507 => {
                let mut dxf: Dxf = dxf_of_props(d, 6);
                crate::look::palette_in_dxf(&mut dxf, palette);
                rule.unknown.push(RawXml {
                    after: "dxf".into(),
                    xml: bo_xlsx::dxf_xml(&dxf, "x14:"),
                });
                rule.dxf = Some(Box::new(dxf));
            }
            1157 => rule.color_scale = Some(ColorScale::default()),
            // §2.4.44 BrtBeginDatabar14
            1051 => {
                let flags = u16_at(d, 9)?;
                let bit = |k: u32| flags >> k & 1 != 0;
                let axis = u8_at(d, 8)?;
                let pick = |v: u8, names: [&str; 2]| {
                    let k = usize::from(v).checked_sub(1)?;
                    names.get(k).map(|n| (*n).to_owned())
                };
                rule.data_bar = Some(DataBar {
                    show_value: (u8_at(d, 6)? == 0).then_some(false),
                    x14: Some(DataBarX14 {
                        min_length: Some(u8_at(d, 4)?.min(100).into()),
                        max_length: Some(u8_at(d, 5)?.min(100).into()),
                        border: bit(0),
                        gradient: (!bit(1)).then_some(false),
                        direction: pick(u8_at(d, 7)?, ["leftToRight", "rightToLeft"]),
                        negative_same_color: !bit(2),
                        negative_same_border: bit(3).then_some(false),
                        axis_position: pick(axis, ["middle", "none"]),
                        ..DataBarX14::default()
                    }),
                    ..DataBar::default()
                });
                let slots: [(bool, BarColor); 5] = [
                    (axis != 2, |b| &mut b.axis_color),
                    (bit(3) && bit(0), |b| &mut b.negative_border_color),
                    (bit(2), |b| &mut b.negative_fill_color),
                    (bit(0), |b| &mut b.border_color),
                    (!self.adds, |b| &mut b.fill_color),
                ];
                self.colors = slots.iter().filter(|s| s.0).map(|s| s.1).collect();
            }
            // §2.4.92 BrtBeginIconSet14
            1052 => {
                let flags = u16_at(d, 8)?;
                let custom = flags & 1 != 0;
                rule.icon_set = Some(IconSet {
                    icon_set: Some(icons_of(u32_at(d, 4)?).to_owned())
                        .filter(|n| n != "3TrafficLights1"),
                    show_value: (flags & 2 != 0).then_some(false),
                    reverse: (flags & 4 != 0 && !custom).then_some(true),
                    custom,
                    ..IconSet::default()
                });
            }
            // §2.4.332 BrtCFIcon
            1112 => {
                if let Some(i) = &mut rule.icon_set {
                    let set = icons_of(u32_at(d, 4)?).to_owned();
                    let id = u32_at(d, 8)?;
                    i.icons.push(CfIcon {
                        id: if set == "NoIcons" { 0 } else { id },
                        set,
                    });
                }
            }
            // §2.4.335 BrtCFVO14
            1050 => {
                let h = Header::read(d)?;
                let at = h.size;
                let kind = match u32_at(d, at)? {
                    2 => "min",
                    3 => "max",
                    4 => "percent",
                    5 => "percentile",
                    7 => "formula",
                    8 => "autoMin",
                    9 => "autoMax",
                    _ => "num",
                };
                let number = f64_at(d, at + 4)?;
                let plain = !matches!(kind, "min" | "max" | "autoMin" | "autoMax");
                let mut p = Cfvo {
                    val: h
                        .text(0, ctx, base)
                        .or_else(|| (plain && number.is_finite()).then(|| number.to_string())),
                    kind: kind.into(),
                    gte: None,
                };
                if let Some(i) = &mut rule.icon_set {
                    p.gte = (u32_at(d, at + 16)? == 0).then_some(false);
                    i.cfvos.push(p);
                } else if let Some(b) = bar {
                    b.cfvos.push(p);
                } else if let Some(c) = &mut rule.color_scale {
                    c.cfvos.push(p);
                }
            }
            // §2.4.338 BrtColor14
            1055 => {
                let c = color(4)?;
                if let Some(b) = bar {
                    if let Some(slot) = self.colors.pop() {
                        *slot(b) = c;
                    }
                } else if let Some(s) = &mut rule.color_scale {
                    s.colors.extend(c);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Puts what was read on `ws`, whose older rules are there already.
    pub(crate) fn finish(self, ws: &mut Worksheet) {
        ws.sparkline_groups = self.groups;
        ws.sparkline_groups.retain(|g| !g.sparklines.is_empty());
        ws.data_validations.extend(self.validations);
        for mut f in self.formats {
            f.rules.retain_mut(|r| {
                let older = (ws.conditional_formats.iter_mut())
                    .flat_map(|f| &mut f.rules)
                    .find(|o| o.ext_id.is_some() && o.ext_id == r.ext_id);
                let Some(older) = older else {
                    return true;
                };
                if let Some(bar) = r.data_bar.take().and_then(|b| b.x14) {
                    older.data_bar.get_or_insert_with(DataBar::default).x14 = Some(bar);
                }
                false
            });
            if !f.rules.is_empty() && !f.sqref.is_empty() {
                ws.conditional_formats.push(f);
            }
        }
        // A rule that only names one it does not find.
        for r in (ws.conditional_formats.iter_mut())
            .filter(|f| !f.ext)
            .flat_map(|f| &mut f.rules)
        {
            if r.data_bar.as_ref().is_none_or(|b| b.x14.is_none()) {
                r.ext_id = None;
            }
        }
    }
}
