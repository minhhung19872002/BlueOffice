//! How a `.xlsb` workbook looks ([MS-XLSB]): the styles part, and of each sheet its columns,
//! rows, merged cells, view, links and page setup.

use crate::bytes::{f64_at, i16_at, i32_at, u16_at, u32_at, u8_at};
use crate::filters::XlsbFilter;
use crate::look::{
    corner, edge, first_fills, font_scheme, from_palette, gradient_fill, palette_in_dxf, pane,
    pattern_fill, protection, rgb, select, tint, twips, underline, vertical_position, Align,
    MAX_COLS, MAX_ROWS,
};
use crate::protect::SheetProtection;
use crate::rules::{dxf_of_props, XlsbRules};
use crate::sheet::Lost;
use crate::xls_formula::FormulaCtx;
use crate::xls_look::{
    col_info, fit, header_footer_flags, margins, number_formats, settle_columns, settle_page,
    PageNumbers,
};
use crate::xlsb::{records, wide_string, Rec, BRT_FMT, BRT_ROW_HDR, BRT_XF};
use crate::xlsb_ext::Later;
use crate::Result;
use bo_model::sheet::{
    Border, CellRange, CellRef, CellStyle, CellXf, Fill, Font, Hyperlink, PaneState, RowInfo,
    SheetColor, SheetView, Stylesheet, Worksheet,
};
use bo_opc::Relationship;
use std::collections::{BTreeSet, HashMap};

// [MS-XLSB] §2.3 record types.
const BRT_FONT: u32 = 43;
const BRT_FILL: u32 = 45;
const BRT_BORDER: u32 = 46;
const BRT_STYLE: u32 = 48;
const BRT_COL_INFO: u32 = 60;
const BRT_DVAL: u32 = 64;
const BRT_BEGIN_WS_VIEW: u32 = 137;
const BRT_WS_PROP: u32 = 147;
const BRT_PANE: u32 = 151;
const BRT_SEL: u32 = 152;
const BRT_MERGE_CELL: u32 = 176;
const BRT_BEGIN_RW_BRK: u32 = 392;
const BRT_BEGIN_COL_BRK: u32 = 394;
const BRT_BRK: u32 = 396;
const BRT_INDEXED_COLOR: u32 = 475;
const BRT_MARGINS: u32 = 476;
const BRT_PRINT_OPTIONS: u32 = 477;
const BRT_PAGE_SETUP: u32 = 478;
const BRT_BEGIN_HEADER_FOOTER: u32 = 479;
const BRT_WS_FMT_INFO: u32 = 485;
const BRT_HLINK: u32 = 494;
const BRT_DXF: u32 = 507;
const BRT_BEGIN_CELL_XFS: u32 = 617;
const BRT_END_CELL_XFS: u32 = 618;
const BRT_BEGIN_CELL_STYLE_XFS: u32 = 626;
const BRT_END_CELL_STYLE_XFS: u32 = 627;

/// Most fonts, fills, borders or formats taken from a file.
const MAX_LIST: usize = 65_536;

/// The BrtColor at `off` for the tab of a sheet; indexed colours are of the default palette.
pub(crate) fn tab_color(d: &[u8], off: usize) -> Option<SheetColor> {
    color(d, off, &[])
}

/// BrtColor: 8 bytes.
fn color(d: &[u8], off: usize, palette: &[SheetColor]) -> Option<SheetColor> {
    let kind = u8_at(d, off).ok()? >> 1;
    let index = u32::from(u8_at(d, off + 1).ok()?);
    let mut c = match kind {
        0 => return None,
        1 => from_palette(
            SheetColor {
                indexed: Some(index),
                ..SheetColor::default()
            },
            palette,
        ),
        2 => rgb(
            u8_at(d, off + 4).ok()?,
            u8_at(d, off + 5).ok()?,
            u8_at(d, off + 6).ok()?,
        ),
        _ => SheetColor {
            theme: Some(index).filter(|t| *t < 12),
            ..SheetColor::default()
        },
    };
    c.tint = tint(i16_at(d, off + 2).ok()?);
    Some(c)
}

fn font(d: &[u8], palette: &[SheetColor]) -> Font {
    let flags = u16_at(d, 2).unwrap_or(0);
    let name = wide_string(d, 21).map(|s| s.0).unwrap_or_default();
    Font {
        name: Some(name).filter(|n| !n.is_empty()),
        size: twips(u16_at(d, 0).unwrap_or(0)).filter(|s| *s >= 1.0),
        italic: flags & 0x02 != 0,
        strike: flags & 0x08 != 0,
        outline: flags & 0x10 != 0,
        shadow: flags & 0x20 != 0,
        condense: flags & 0x40 != 0,
        extend: flags & 0x80 != 0,
        bold: u16_at(d, 4).unwrap_or(0) >= 600,
        vert_align: vertical_position(u16_at(d, 6).unwrap_or(0)),
        underline: underline(u8_at(d, 8).unwrap_or(0)),
        family: u8_at(d, 9).ok().filter(|f| *f != 0).map(u32::from),
        charset: u8_at(d, 10).ok().filter(|c| *c > 1).map(u32::from),
        color: color(d, 12, palette),
        scheme: font_scheme(u8_at(d, 20).unwrap_or(0)),
    }
}

fn fill(d: &[u8], palette: &[SheetColor]) -> Fill {
    /// The pattern number that says there is a gradient.
    const GRADIENT: u32 = 0x28;
    let fls = u32_at(d, 0).unwrap_or(0);
    if fls != GRADIENT {
        return pattern_fill(fls, color(d, 4, palette), color(d, 12, palette));
    }
    let v = |k: usize| f64_at(d, 24 + 8 * k).unwrap_or(0.0);
    let count = u32_at(d, 64).unwrap_or(0).min(256) as usize;
    let stops = (0..count)
        .map_while(|k| {
            let at = 68 + 16 * k;
            let place = f64_at(d, at + 8).ok()?;
            Some((place, color(d, at, palette).unwrap_or_default()))
        })
        .filter(|(place, _)| (0.0..=1.0).contains(place))
        .collect();
    let kind = u32_at(d, 20).unwrap_or(0);
    gradient_fill(kind, v(0), [v(1), v(2), v(3), v(4)], stops)
}

fn border(d: &[u8], palette: &[SheetColor]) -> Border {
    let flags = u8_at(d, 0).unwrap_or(0);
    let line = |k: usize| {
        let at = 1 + 10 * k;
        edge(u8_at(d, at).unwrap_or(0).into(), color(d, at + 2, palette))
    };
    Border {
        top: line(0),
        bottom: line(1),
        left: line(2),
        right: line(3),
        diagonal: line(4),
        diagonal_down: flags & 1 != 0,
        diagonal_up: flags & 2 != 0,
        ..Border::default()
    }
}

/// BrtXF of a cell or of a style.
fn xf(d: &[u8], cell: bool) -> CellXf {
    let at = |off| u16_at(d, off).unwrap_or(0);
    let flags = u32::from(at(12));
    let set = |bit: u8| {
        let own = cell && u8_at(d, 14).is_ok_and(|v| v & bit != 0);
        own.then_some(true)
    };
    let align = Align {
        horizontal: flags & 7,
        vertical: flags >> 3 & 7,
        wrap: flags & 0x40 != 0,
        justify_last: flags & 0x80 != 0,
        shrink: flags & 0x100 != 0,
        indent: u8_at(d, 11).unwrap_or(0).min(250).into(),
        rotation: u8_at(d, 10).unwrap_or(0).into(),
        reading_order: flags >> 10 & 3,
    };
    CellXf {
        num_fmt_id: at(2).into(),
        font_id: at(4).into(),
        fill_id: at(6).into(),
        border_id: at(8).into(),
        xf_id: cell.then(|| at(0).into()),
        apply_number_format: set(0x01),
        apply_font: set(0x02),
        apply_alignment: set(0x04),
        apply_border: set(0x08),
        apply_fill: set(0x10),
        apply_protection: set(0x20),
        quote_prefix: flags & 0x8000 != 0,
        pivot_button: flags & 0x4000 != 0,
        alignment: align.build(),
        protection: protection(flags & 0x1000 != 0, flags & 0x2000 != 0),
        ..CellXf::default()
    }
}

/// The styles part.
#[derive(Debug, Default)]
pub(crate) struct Look {
    pub styles: Stylesheet,
    /// Colours 8 to 63, when the workbook has its own.
    palette: Vec<SheetColor>,
}

impl Look {
    /// The number of a format, 0 when there is none with it.
    pub fn style(&self, v: u32) -> u32 {
        if (v as usize) < self.styles.cell_xfs.len() {
            v
        } else {
            0
        }
    }
}

pub(crate) fn read_styles(b: &[u8]) -> Look {
    // The palette comes last in the part. Numbers 0 to 7 are never changed.
    let palette: Vec<SheetColor> = records(b)
        .filter(|r| r.typ == BRT_INDEXED_COLOR && r.data.len() >= 3)
        .take(64)
        .skip(8)
        .map(|r| rgb(r.data[0], r.data[1], r.data[2]))
        .collect();
    let mut out = Stylesheet::default();
    let mut formats = HashMap::new();
    let mut names = BTreeSet::new();
    // Which list an XF belongs to; those of differential formats are none of them.
    let mut list = None;
    for Rec { typ, data: d } in records(b) {
        match typ {
            BRT_FMT => {
                if let (Ok(id), Ok((s, _))) = (u16_at(d, 0), wide_string(d, 2)) {
                    formats.insert(id, s);
                }
            }
            BRT_FONT if out.fonts.len() < MAX_LIST => out.fonts.push(font(d, &palette)),
            BRT_FILL if out.fills.len() < MAX_LIST => out.fills.push(fill(d, &palette)),
            BRT_BORDER if out.borders.len() < MAX_LIST => out.borders.push(border(d, &palette)),
            BRT_BEGIN_CELL_XFS => list = Some(true),
            BRT_BEGIN_CELL_STYLE_XFS => list = Some(false),
            BRT_END_CELL_XFS | BRT_END_CELL_STYLE_XFS => list = None,
            BRT_XF => match list {
                Some(true) if out.cell_xfs.len() < MAX_LIST => out.cell_xfs.push(xf(d, true)),
                Some(false) if out.cell_style_xfs.len() < MAX_LIST => {
                    out.cell_style_xfs.push(xf(d, false));
                }
                _ => {}
            },
            BRT_DXF if out.dxfs.len() < MAX_LIST => {
                let mut dxf = dxf_of_props(d, 2);
                palette_in_dxf(&mut dxf, &palette);
                out.dxfs.push(dxf);
            }
            BRT_STYLE => {
                if let (Ok(xf_id), Ok(flags), Ok((name, _))) =
                    (u32_at(d, 0), u16_at(d, 4), wide_string(d, 8))
                {
                    let id = u32::from(u8_at(d, 6).unwrap_or(0));
                    let level = u32::from(u8_at(d, 7).unwrap_or(0));
                    if names.insert(name.to_lowercase()) {
                        out.cell_styles.push(CellStyle {
                            name,
                            xf_id,
                            builtin_id: (flags & 1 != 0).then_some(id),
                            i_level: (flags & 1 != 0 && (id == 1 || id == 2)).then_some(level),
                            hidden: flags & 2 != 0,
                            custom_builtin: flags & 5 == 5,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    settle(&mut out);
    out.num_fmts = number_formats(&out, &formats);
    Look {
        styles: out,
        palette,
    }
}

/// Every number points at something, and the lists have what each workbook needs.
fn settle(s: &mut Stylesheet) {
    let usual = Stylesheet::default_styles();
    if s.fonts.is_empty() {
        s.fonts = usual.fonts;
    }
    if s.fills.is_empty() {
        s.fills = first_fills();
    }
    if s.borders.is_empty() {
        s.borders = usual.borders;
    }
    if s.cell_style_xfs.is_empty() {
        s.cell_style_xfs = usual.cell_style_xfs;
    }
    if s.cell_xfs.is_empty() {
        s.cell_xfs = usual.cell_xfs;
    }
    let inside = |id: &mut u32, len: usize| {
        if *id as usize >= len {
            *id = 0;
        }
    };
    let parents = s.cell_style_xfs.len();
    for x in s.cell_xfs.iter_mut().chain(&mut s.cell_style_xfs) {
        inside(&mut x.font_id, s.fonts.len());
        inside(&mut x.fill_id, s.fills.len());
        inside(&mut x.border_id, s.borders.len());
        if let Some(parent) = &mut x.xf_id {
            inside(parent, parents);
        }
    }
    s.cell_styles.retain(|c| (c.xf_id as usize) < parents);
}

/// First and last row, first and last column.
pub(crate) fn rfx(d: &[u8], off: usize) -> Option<CellRange> {
    let at = |k: usize| u32_at(d, off + 4 * k).ok();
    let (r1, r2, c1, c2) = (at(0)?, at(1)?, at(2)?, at(3)?);
    (r1 <= r2 && r2 < MAX_ROWS && c1 <= c2 && c2 < MAX_COLS)
        .then(|| CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2)))
}

/// The frame of a sheet part: all but its cells and notes.
pub(crate) fn read_frame(
    b: &[u8],
    rels: &[Relationship],
    look: &Look,
    ctx: &FormulaCtx,
) -> (Worksheet, BTreeSet<Lost>) {
    let mut ws = Worksheet::default();
    let mut state = State::default();
    let mut rules = XlsbRules::default();
    let mut filter = XlsbFilter::default();
    let mut guard = SheetProtection::default();
    let mut later = Later::default();
    let dxfs = look.styles.dxfs.len();
    for rec in records(b) {
        let _ = state.record(rec, rels, look, &mut ws);
        if filter.record(rec.typ, rec.data).is_err() {
            state.lost.insert(Lost::Filters);
        }
        let _ = guard.xlsb(rec.typ, rec.data);
        // What cannot be read is told, not passed over.
        if later.record(rec.typ, rec.data, ctx, &look.palette).is_err() {
            state.lost.insert(match rec.typ {
                1041 | 1043 => Lost::Sparklines,
                1053 => Lost::Validation,
                _ => Lost::ConditionalFormats,
            });
        }
        let rule = rules.record(rec.typ, rec.data, ctx, &look.palette, dxfs);
        if rule.is_err() {
            state.lost.insert(if rec.typ == BRT_DVAL {
                Lost::Validation
            } else {
                Lost::ConditionalFormats
            });
        }
    }
    (ws.conditional_formats, ws.data_validations) = rules.finish();
    later.finish(&mut ws);
    ws.auto_filter = filter.finish(dxfs);
    if guard.ranges {
        state.lost.insert(Lost::Protection);
    }
    ws.unknown.extend(guard.finish());
    settle_columns(&mut ws);
    if let Some((wide, tall)) = state.fit {
        fit(&mut ws.page_setup, wide, tall);
    }
    ws.views = vec![state.view.unwrap_or_default()];
    settle_page(&mut ws);
    (ws, state.lost)
}

#[derive(Debug, Default)]
struct State {
    view: Option<SheetView>,
    default_height: u16,
    fit: Option<(u32, u32)>,
    /// The breaks that follow are those of columns.
    columns: bool,
    lost: BTreeSet<Lost>,
}

impl State {
    fn record(
        &mut self,
        rec: Rec<'_>,
        rels: &[Relationship],
        look: &Look,
        ws: &mut Worksheet,
    ) -> Result<()> {
        let d = rec.data;
        let p = &mut ws.page_setup;
        match rec.typ {
            BRT_ROW_HDR => {
                let row = u32_at(d, 0)?;
                let height = u16_at(d, 8)?;
                let (thick, flags) = (u8_at(d, 10)?, u8_at(d, 11)?);
                let own = flags & 0x20 != 0;
                let style = (flags & 0x40 != 0).then_some(look.style(u32_at(d, 4)?));
                let info = RowInfo {
                    height: twips(height).filter(|_| own || height != self.default_height),
                    custom_height: own,
                    hidden: flags & 0x10 != 0,
                    outline_level: flags & 7,
                    collapsed: flags & 0x08 != 0,
                    style: style.filter(|s| *s != 0),
                    thick_top: thick & 1 != 0,
                    thick_bot: thick & 2 != 0,
                    attrs: Vec::new(),
                };
                if row < MAX_ROWS && info != RowInfo::default() {
                    ws.rows.insert(row, info);
                }
            }
            BRT_COL_INFO => {
                let (first, last) = (u32_at(d, 0)?, u32_at(d, 4)?.min(MAX_COLS - 1));
                if first <= last && ws.cols.len() < MAX_COLS as usize {
                    let style = look.style(u32_at(d, 12)?);
                    ws.cols.push(col_info(
                        (first, last),
                        u32_at(d, 8)?,
                        style,
                        u16_at(d, 16)?,
                    ));
                }
            }
            BRT_WS_FMT_INFO => {
                let width = u32_at(d, 0)?;
                let flags = u16_at(d, 8)?;
                self.default_height = u16_at(d, 6)?;
                let f = &mut ws.format;
                f.default_col_width = (width <= 255 * 256).then(|| f64::from(width) / 256.0);
                f.base_col_width = Some(u16_at(d, 4)?.into()).filter(|w| *w != 8);
                f.default_row_height = twips(self.default_height);
                f.custom_height = flags & 1 != 0;
                f.zero_height = flags & 2 != 0;
            }
            BRT_WS_PROP => {
                let flags = u16_at(d, 0)?;
                ws.props.summary_below = (flags & 0x40 == 0).then_some(false);
                ws.props.summary_right = (flags & 0x80 == 0).then_some(false);
                ws.props.fit_to_page = (flags & 0x100 != 0).then_some(true);
                ws.props.tab_color = color(d, 3, &look.palette);
            }
            BRT_BEGIN_WS_VIEW if self.view.is_none() => self.view = Some(view(d)?),
            BRT_PANE => {
                let flags = u8_at(d, 28)?;
                let state = match flags & 3 {
                    3 => PaneState::Frozen,
                    1 => PaneState::FrozenSplit,
                    _ => PaneState::Split,
                };
                if let Some(v) = &mut self.view {
                    v.pane = pane(
                        (f64_at(d, 0)?, f64_at(d, 8)?),
                        (u32_at(d, 16)?, u32_at(d, 20)?),
                        u32_at(d, 24)?,
                        state,
                    );
                }
            }
            BRT_SEL => {
                let n = (u32_at(d, 16)? as usize).min(1000);
                let list: Vec<String> = (0..n)
                    .map_while(|k| rfx(d, 20 + 16 * k))
                    .map(|r| r.to_string())
                    .collect();
                if let Some(v) = &mut self.view {
                    let active = (u32_at(d, 4)?, u32_at(d, 8)?);
                    select(v, u32_at(d, 0)?, active, &list.join(" "));
                }
            }
            BRT_MERGE_CELL => {
                let range = rfx(d, 0).filter(|r| r.first != r.last);
                if ws.merges.len() < MAX_LIST {
                    ws.merges.extend(range);
                }
            }
            BRT_HLINK => {
                let Some(range) = rfx(d, 0).filter(|_| ws.hyperlinks.len() < MAX_LIST) else {
                    return Ok(());
                };
                let mut at = 16;
                let mut next = || -> Result<Option<String>> {
                    let (s, used) = wide_string(d, at)?;
                    at += used;
                    Ok(Some(s).filter(|s| !s.is_empty()))
                };
                let (id, location, tooltip, display) = (next()?, next()?, next()?, next()?);
                let rel = id.and_then(|id| rels.iter().find(|r| r.id == id));
                ws.hyperlinks.push(Hyperlink {
                    range,
                    target: rel.map(|r| r.target.clone()),
                    location,
                    display,
                    tooltip,
                });
            }
            BRT_MARGINS => {
                let mut all = [None; 6];
                for (k, m) in all.iter_mut().enumerate() {
                    *m = Some(f64_at(d, 8 * k)?);
                }
                p.margins = Some(margins(all));
            }
            BRT_PRINT_OPTIONS => {
                let flags = u16_at(d, 0)?;
                p.horizontal_centered = flags & 1 != 0;
                p.vertical_centered = flags & 2 != 0;
                p.print_headings = flags & 4 != 0;
                p.print_grid_lines = flags & 8 != 0;
            }
            BRT_PAGE_SETUP => {
                let flags = u16_at(d, 32)?;
                self.fit = Some((u32_at(d, 24)?, u32_at(d, 28)?));
                let page = PageNumbers {
                    paper: u32_at(d, 0)?,
                    scale: u32_at(d, 4)?,
                    first: i32_at(d, 20)?,
                    set: true,
                    oriented: flags & 0x40 == 0,
                    landscape: flags & 0x02 != 0,
                    over_then_down: flags & 0x01 != 0,
                    black_and_white: flags & 0x08 != 0,
                    draft: flags & 0x10 != 0,
                    comments: flags & 0x20 != 0,
                    use_first: flags & 0x80 != 0,
                    comments_at_end: flags & 0x100 != 0,
                };
                page.write(p);
            }
            BRT_BEGIN_HEADER_FOOTER => {
                header_footer_flags(p, u16_at(d, 0)?);
                let mut at = 2;
                let mut texts = [None, None, None, None, None, None];
                for text in &mut texts {
                    let (s, used) = wide_string(d, at)?;
                    at += used;
                    *text = Some(s).filter(|s| !s.is_empty());
                }
                [
                    p.odd_header,
                    p.odd_footer,
                    p.even_header,
                    p.even_footer,
                    p.first_header,
                    p.first_footer,
                ] = texts;
            }
            BRT_BEGIN_RW_BRK => self.columns = false,
            BRT_BEGIN_COL_BRK => self.columns = true,
            BRT_BRK => {
                let (limit, list) = if self.columns {
                    (MAX_COLS, &mut p.col_breaks)
                } else {
                    (MAX_ROWS, &mut p.row_breaks)
                };
                // The number is that of the first row or column of the next page.
                let at = u32_at(d, 0)?.checked_sub(1).filter(|v| *v < limit);
                if list.len() < MAX_LIST {
                    list.extend(at);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// BrtBeginWsView.
fn view(d: &[u8]) -> Result<SheetView> {
    let flags = u16_at(d, 0)?;
    let off = |bit: u16| (flags & bit == 0).then_some(false);
    let mut v = SheetView {
        show_grid_lines: off(0x04),
        show_headers: off(0x08),
        right_to_left: flags & 0x20 != 0,
        tab_selected: flags & 0x40 != 0,
        top_left_cell: corner(u32_at(d, 6)?, u32_at(d, 10)?),
        zoom_scale: Some(u32::from(u16_at(d, 18)?)).filter(|z| (10..=400).contains(z) && *z != 100),
        ..SheetView::default()
    };
    let mut say = |yes: bool, name: &str, value: &str| {
        if yes {
            v.attrs.push((name.into(), value.into()));
        }
    };
    say(flags & 0x02 != 0, "showFormulas", "1");
    say(flags & 0x10 == 0, "showZeros", "0");
    say(flags & 0x100 == 0, "showOutlineSymbols", "0");
    match u32_at(d, 2)? {
        1 => say(true, "view", "pageBreakPreview"),
        2 => say(true, "view", "pageLayout"),
        _ => {}
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            let mut state = State { view: Some(SheetView::default()), ..State::default() };
            let mut ws = Worksheet::default();
            for typ in 0..700 {
                let _ = state.record(Rec { typ, data: &data }, &[], &Look::default(), &mut ws);
            }
            settle_columns(&mut ws);
            settle_page(&mut ws);
            let all: Vec<u8> = [BRT_FONT, BRT_FILL, BRT_BORDER, BRT_BEGIN_CELL_XFS, BRT_XF, BRT_STYLE]
                .iter()
                .flat_map(|t| crate::xlsb::tests::brt(*t, &data))
                .collect();
            let _ = read_styles(&all);
        }
    }
}
