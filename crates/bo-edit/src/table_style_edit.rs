//! Editing table styles part by part (Modify Style of a table style: "Apply formatting to").
//!
//! ECMA-376 Part 1: §17.7.6 table styles, §17.7.6.6 tblStylePr, §17.18.89
//! ST_TblStyleOverrideType, §17.7.6.7 tblStyleRowBandSize, §17.7.6.5 tblStyleColBandSize.

use crate::styles::BorderSpec;
use crate::{EditError, Op, Result, Selection, Session};
use bo_model::table_style::{TablePart, TablePartKind as K};
use bo_model::theme_color::ColorSpec;
use bo_model::{
    Border, Borders, CellVAlign, HalfPoints, Raw, RunProps, Style, StyleKind, TableProps,
};
use serde::{Deserialize, Serialize};

/// The parts in the dialog's order with their file names.
const PARTS: [(&str, K); 13] = [
    ("wholeTable", K::Whole),
    ("firstRow", K::FirstRow),
    ("lastRow", K::LastRow),
    ("firstCol", K::FirstCol),
    ("lastCol", K::LastCol),
    ("band1Vert", K::Band1Vert),
    ("band2Vert", K::Band2Vert),
    ("band1Horz", K::Band1Horz),
    ("band2Horz", K::Band2Horz),
    ("neCell", K::NeCell),
    ("nwCell", K::NwCell),
    ("seCell", K::SeCell),
    ("swCell", K::SwCell),
];

/// Which lines of a part are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartLines {
    /// No line.
    None,
    /// The part's outline.
    Outside,
    /// Outline and inside lines.
    All,
    /// Some other set (kept as it is).
    Custom,
}

/// The formatting of one part of a table style; `None` = not set by the part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TablePartSpec {
    /// `ST_TblStyleOverrideType` name (`wholeTable`, `firstRow`, …).
    pub part: String,
    /// Latin font (§17.3.2.26).
    #[serde(default)]
    pub font: Option<String>,
    /// Half-points (§17.3.2.38).
    #[serde(default)]
    pub size: Option<u32>,
    /// §17.3.2.1.
    #[serde(default)]
    pub bold: Option<bool>,
    /// §17.3.2.16.
    #[serde(default)]
    pub italic: Option<bool>,
    /// Text colour `RRGGBB`.
    #[serde(default)]
    pub color: Option<String>,
    /// Cell fill `RRGGBB` (§17.4.32 shd).
    #[serde(default)]
    pub fill: Option<String>,
    /// Lines (§17.4.66 tcBorders).
    #[serde(default)]
    pub lines: Option<PartLines>,
    /// How the lines look.
    #[serde(default)]
    pub border: Option<BorderSpec>,
    /// `top`, `center` or `bottom` (§17.4.84 vAlign).
    #[serde(default)]
    pub v_align: Option<String>,
}

fn lines_of(b: &Borders) -> PartLines {
    let on = |e: &Option<Border>| e.as_ref().is_some_and(Border::is_visible);
    let outer = [&b.top, &b.left, &b.bottom, &b.right].map(on);
    let inner = [on(&b.inside_h), on(&b.inside_v)];
    match (outer, inner) {
        ([true, true, true, true], [true, true]) => PartLines::All,
        ([true, true, true, true], [false, false]) => PartLines::Outside,
        ([false, false, false, false], [false, false]) => PartLines::None,
        _ => PartLines::Custom,
    }
}

fn spec(name: &str, rpr: &RunProps, part: Option<&TablePart>) -> TablePartSpec {
    let cell = part.map(|p| &p.cell);
    let borders = cell.and_then(|c| c.borders.as_ref());
    let line = borders.and_then(|b| {
        [
            &b.top,
            &b.left,
            &b.bottom,
            &b.right,
            &b.inside_h,
            &b.inside_v,
        ]
        .into_iter()
        .flatten()
        .find(|e| e.is_visible())
    });
    TablePartSpec {
        part: name.to_owned(),
        font: rpr.font.clone(),
        size: rpr.size.map(|s| s.0),
        bold: rpr.bold,
        italic: rpr.italic,
        color: ColorSpec::text(rpr.color, rpr.theme_color.as_ref()),
        fill: cell.and_then(|c| ColorSpec::text(c.shading, c.shading_theme.as_ref())),
        lines: borders.map(lines_of),
        border: line.map(|e| BorderSpec {
            style: e.style.clone(),
            size: e.size,
            color: ColorSpec::text(e.color, e.theme.as_ref()),
        }),
        v_align: cell.and_then(|c| c.v_align).map(|v| {
            match v {
                CellVAlign::Top => "top",
                CellVAlign::Center => "center",
                CellVAlign::Bottom => "bottom",
            }
            .to_owned()
        }),
    }
}

fn set_text(r: &mut RunProps, new: &TablePartSpec, cur: &TablePartSpec) {
    if new.font != cur.font {
        r.font.clone_from(&new.font);
        r.font_h_ansi.clone_from(&new.font);
        r.theme_ascii = None;
        r.theme_h_ansi = None;
    }
    if new.size != cur.size {
        r.size = new.size.map(|v| HalfPoints(v.clamp(2, 3276)));
    }
    if new.bold != cur.bold {
        r.bold = new.bold;
    }
    if new.italic != cur.italic {
        r.italic = new.italic;
    }
    if new.color != cur.color {
        (r.color, r.theme_color) = ColorSpec::split(new.color.as_deref());
    }
}

fn set_cell(p: &mut TablePart, new: &TablePartSpec, cur: &TablePartSpec) {
    let c = &mut p.cell;
    if new.fill != cur.fill {
        (c.shading, c.shading_theme) = ColorSpec::split(new.fill.as_deref());
        c.shading_pattern = None;
    }
    if new.v_align != cur.v_align {
        c.v_align = match new.v_align.as_deref() {
            Some("top") => Some(CellVAlign::Top),
            Some("center") => Some(CellVAlign::Center),
            Some("bottom") => Some(CellVAlign::Bottom),
            _ => None,
        };
    }
    if (new.lines, &new.border) == (cur.lines, &cur.border) {
        return;
    }
    let mut line = Border::single(4);
    if let Some(b) = &new.border {
        line.style = Some(b.style.trim())
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("single")
            .to_owned();
        line.size = b.size.clamp(2, 96);
        (line.color, line.theme) = ColorSpec::split(b.color.as_deref());
    }
    let mut off = Border::single(0);
    off.style = "nil".into();
    c.borders = match new.lines {
        None => None,
        Some(PartLines::None) => Some(all_edges(&off, &off)),
        Some(PartLines::Outside) => Some(all_edges(&line, &off)),
        Some(PartLines::All) => Some(all_edges(&line, &line)),
        // Other sets keep their edges and take the new line.
        Some(PartLines::Custom) => c.borders.clone().map(|mut b| {
            for e in [
                &mut b.top,
                &mut b.left,
                &mut b.bottom,
                &mut b.right,
                &mut b.inside_h,
                &mut b.inside_v,
            ]
            .into_iter()
            .flatten()
            .filter(|e| e.is_visible())
            {
                *e = line.clone();
            }
            b
        }),
    };
}

fn all_edges(outer: &Border, inner: &Border) -> Borders {
    Borders {
        top: Some(outer.clone()),
        left: Some(outer.clone()),
        bottom: Some(outer.clone()),
        right: Some(outer.clone()),
        inside_h: Some(inner.clone()),
        inside_v: Some(inner.clone()),
    }
}

/// Bands need a size to show (§17.7.6.7, §17.7.6.5): one row / column when none is given.
fn band_size(st: &mut Style, kind: K) {
    let name = match kind {
        K::Band1Horz | K::Band2Horz => "tblStyleRowBandSize",
        K::Band1Vert | K::Band2Vert => "tblStyleColBandSize",
        _ => return,
    };
    let props = st.tblpr.get_or_insert_with(TableProps::default);
    if !props.unknown.iter().any(|r| r.xml.contains(name)) {
        props
            .unknown
            .push(Raw::new(format!("<w:{name} w:val=\"1\"/>"), 0));
    }
}

/// The parts of table style `id` (its base styles folded in), in the dialog's order.
fn parts_in(sheet: &bo_model::StyleSheet, id: &str) -> Result<Vec<TablePartSpec>> {
    sheet
        .styles
        .iter()
        .find(|s| s.id == id && s.kind == StyleKind::Table)
        .ok_or_else(|| EditError::Unsupported("noStyle".into()))?;
    let st = sheet.table_style(id);
    let none = RunProps::default();
    // Lines of the style's own table properties (§17.4.39 tblBorders): the whole table's.
    let lines = (sheet.chain(id).into_iter().rev())
        .filter(|s| s.kind == StyleKind::Table)
        .find_map(|s| s.tblpr.as_ref()?.borders.clone());
    Ok(PARTS
        .iter()
        .map(|(name, kind)| {
            let part = st
                .as_ref()
                .and_then(|s| s.parts.iter().find(|p| p.kind == *kind));
            let own = part.map_or(&none, |p| &p.rpr);
            if *kind == K::Whole && lines.is_some() {
                let mut p = part.cloned().unwrap_or_else(|| TablePart::new(K::Whole));
                p.cell.borders = p.cell.borders.or_else(|| lines.clone());
                let base = st.as_ref().map_or(&none, |s| &s.rpr);
                return spec(name, &own.inherit(base), Some(&p));
            }
            match (kind, &st) {
                // The style's own text formatting is the whole table's.
                (K::Whole, Some(s)) => spec(name, &own.inherit(&s.rpr), part),
                _ => spec(name, own, part),
            }
        })
        .collect())
}

impl Session {
    /// The parts of table style `id` (its base styles folded in), in the dialog's order.
    pub fn table_style_parts(&self, id: &str) -> Result<Vec<TablePartSpec>> {
        parts_in(&self.doc.styles, id)
    }

    /// Changes parts of table style `id`; what a spec leaves as it was stays untouched. One
    /// undo step.
    pub fn modify_table_style(&mut self, id: &str, parts: &[TablePartSpec]) -> Result<Selection> {
        let mut sheet = self.doc.styles.clone();
        Self::change_parts(&mut sheet, id, parts)?;
        self.set_sheet(sheet)
    }

    /// Adds table style `name` like table style `from` (none: like the default one) with `parts`
    /// changed; gives its id. One undo step.
    pub fn new_table_style(
        &mut self,
        name: &str,
        from: Option<&str>,
        parts: &[TablePartSpec],
    ) -> Result<String> {
        let name = name.trim();
        let mut sheet = self.doc.styles.clone();
        if name.is_empty() {
            return Err(EditError::Unsupported("noName".into()));
        }
        if sheet
            .styles
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name))
        {
            return Err(EditError::Unsupported("nameTaken".into()));
        }
        let mut base: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
        if base.is_empty() {
            base.push_str("TableStyle");
        }
        let mut id = base.clone();
        let mut n = 1;
        while sheet.styles.iter().any(|s| s.id == id) {
            n += 1;
            id = format!("{base}{n}");
        }
        let like = from
            .and_then(|f| sheet.styles.iter().find(|s| s.id == f))
            .filter(|s| s.kind == StyleKind::Table)
            .cloned();
        let mut st = Style::new(&id, name, StyleKind::Table);
        st.custom = true;
        match like {
            Some(l) => {
                st.based_on = l.based_on;
                st.ppr = l.ppr;
                st.rpr = l.rpr;
                st.tblpr = l.tblpr;
                st.table_parts = l.table_parts;
            }
            None => {
                st.based_on = (sheet.default_of(StyleKind::Table)).map(|s| s.id.clone());
            }
        }
        sheet.styles.push(st);
        Self::change_parts(&mut sheet, &id, parts)?;
        self.set_sheet(sheet)?;
        Ok(id)
    }

    fn set_sheet(&mut self, sheet: bo_model::StyleSheet) -> Result<Selection> {
        if sheet == self.doc.styles {
            return Ok(self.selection);
        }
        let old = self.doc.styles.clone();
        self.edit(move |tx, sel| {
            tx.push(Op::Styles {
                old: Box::new(old),
                new: Box::new(sheet),
            })?;
            Ok(sel)
        })
    }

    /// Changes `parts` of table style `id` in `sheet`.
    fn change_parts(
        sheet: &mut bo_model::StyleSheet,
        id: &str,
        parts: &[TablePartSpec],
    ) -> Result<()> {
        let now = parts_in(sheet, id)?;
        let Some(st) = sheet.styles.iter_mut().find(|s| s.id == id) else {
            return Err(EditError::Unsupported("noStyle".into()));
        };
        for new in parts {
            let Some((cur, (_, kind))) = now
                .iter()
                .zip(PARTS.iter())
                .find(|(c, _)| c.part == new.part)
            else {
                return Err(EditError::Unsupported(format!("part {}", new.part)));
            };
            if new == cur {
                continue;
            }
            // The last definition of a part counts.
            let at = st.table_parts.iter().rposition(|p| p.kind == *kind);
            if *kind == K::Whole {
                set_text(&mut st.rpr, new, cur);
                if let Some(p) = at.and_then(|i| st.table_parts.get_mut(i)) {
                    set_text(&mut p.rpr, new, cur);
                    set_cell(p, new, cur);
                    continue;
                }
                let mut p = TablePart::new(*kind);
                set_cell(&mut p, new, cur);
                if p != TablePart::new(*kind) {
                    st.table_parts.push(p);
                }
                continue;
            }
            let i = at.unwrap_or_else(|| {
                st.table_parts.push(TablePart::new(*kind));
                st.table_parts.len() - 1
            });
            if let Some(p) = st.table_parts.get_mut(i) {
                set_text(&mut p.rpr, new, cur);
                set_cell(p, new, cur);
            }
            band_size(st, *kind);
        }
        Ok(())
    }
}
