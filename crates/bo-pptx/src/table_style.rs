//! Table styles — ECMA-376 Part 1, §20.1.4.2.27 tblStyleLst / §20.1.4.2.26
//! tblStyle, applied by `a:tblPr/a:tableStyleId` with the banding flags of
//! §21.1.3.15 tblPr (firstRow, lastRow, firstCol, lastCol, bandRow, bandCol).
//!
//! Styles come from the package's table styles part (`/ppt/tableStyles.xml`)
//! or, when the deck refers to a style it does not define, from the predefined
//! ones ([`crate::table_presets`]) and BlueSlide's first built-in styles below
//! (authored in the same schema, own colours).

use bo_drawingml::color::find_color;
use bo_drawingml::props::{is_fill, parse_effects, parse_fill, parse_line};
use bo_model::slide::{
    Color, ColorKind, Effect, Fill, Line, Presentation, StyleRef, Theme, XmlElement,
};

/// Part name of the table styles part (§13.3.11).
pub const TABLE_STYLES_PART: &str = "/ppt/tableStyles.xml";

/// Content type of the table styles part.
pub const TABLE_STYLES_CT: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml";

/// Style of one table part (§20.1.4.2.* wholeTbl, band1H, firstRow, …).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartStyle {
    /// Cell fill (tcStyle fill).
    pub fill: Option<Fill>,
    /// Text colour (tcTxStyle colour choice).
    pub color: Option<Color>,
    /// Bold text (tcTxStyle `b`), if set.
    pub bold: Option<bool>,
    /// Italic text (tcTxStyle `i`), if set.
    pub italic: Option<bool>,
    /// tcBdr: left, right, top, bottom, insideH, insideV.
    pub borders: [Option<Line>; 6],
    /// Fill of the theme (§20.1.4.2.10 fillRef), used without a `fill`.
    pub fill_ref: Option<StyleRef>,
    /// Lines of the theme (§20.1.4.2.19 lnRef), used without a line of `borders`.
    pub border_refs: [Option<StyleRef>; 6],
}

/// Background of the whole table (§20.1.4.2.25 tblBg).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Background {
    /// Fill.
    pub fill: Option<Fill>,
    /// Fill of the theme (fillRef).
    pub fill_ref: Option<StyleRef>,
    /// Effects of the table.
    pub effects: Vec<Effect>,
    /// Effects of the theme (§20.1.4.2.8 effectRef).
    pub effect_ref: Option<StyleRef>,
}

/// A table style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableStyle {
    /// `styleId` (a GUID).
    pub id: String,
    /// `styleName`.
    pub name: String,
    /// Part styles by element name (`wholeTbl`, `firstRow`, …).
    pub parts: Vec<(String, PartStyle)>,
    /// What is behind the cells.
    pub background: Background,
}

impl TableStyle {
    fn part(&self, name: &str) -> Option<&PartStyle> {
        self.parts.iter().find(|(n, _)| n == name).map(|(_, p)| p)
    }

    /// References into the theme replaced by what they stand for (§20.1.4.1.14 fmtScheme),
    /// its placeholder colour by the colour of the reference.
    #[must_use]
    pub fn in_theme(mut self, theme: Option<&Theme>) -> TableStyle {
        let Some(formats) = theme.map(|t| &t.formats) else {
            return self;
        };
        let nth = |r: &StyleRef| (r.idx as usize).checked_sub(1);
        let fill_of = |r: &StyleRef| {
            let mut f = formats.fill_styles.get(nth(r)?).cloned()?;
            paint(&mut f, r.color.as_ref());
            // A picture would be named by a relationship of the theme.
            (!matches!(f, Fill::Picture(_))).then_some(f)
        };
        for (_, p) in &mut self.parts {
            if let (None, Some(r)) = (&p.fill, &p.fill_ref) {
                p.fill = fill_of(r);
            }
            for (ln, r) in p.borders.iter_mut().zip(&p.border_refs) {
                if let (None, Some(r)) = (&ln, r) {
                    *ln = nth(r)
                        .and_then(|i| formats.line_styles.get(i))
                        .cloned()
                        .map(|mut l| {
                            if let Some(f) = &mut l.fill {
                                paint(f, r.color.as_ref());
                            }
                            l
                        });
                }
            }
        }
        let bg = &mut self.background;
        if let (None, Some(r)) = (&bg.fill, &bg.fill_ref) {
            bg.fill = fill_of(r);
        }
        if let (true, Some(r)) = (bg.effects.is_empty(), &bg.effect_ref) {
            bg.effects = nth(r)
                .and_then(|i| formats.effect_styles.get(i))
                .and_then(|e| e.child("a:effectLst"))
                .map(parse_effects)
                .unwrap_or_default();
        }
        self
    }
}

/// The placeholder colour (`phClr`) of `f` becomes `c`.
fn paint(f: &mut Fill, c: Option<&Color>) {
    let Some(c) = c else { return };
    let put = |to: &mut Color| {
        if matches!(&to.kind, ColorKind::Scheme(n) if n == "phClr") {
            let mut new = c.clone();
            new.mods.append(&mut to.mods);
            *to = new;
        }
    };
    match f {
        Fill::Solid(x) => put(x),
        Fill::Gradient(g) => g.stops.iter_mut().for_each(|s| put(&mut s.color)),
        Fill::Pattern(p) => p.fg.iter_mut().chain(p.bg.iter_mut()).for_each(put),
        Fill::None | Fill::Picture(_) | Fill::Group => {}
    }
}

fn style_ref(el: Option<&XmlElement>) -> Option<StyleRef> {
    let el = el?;
    Some(StyleRef {
        idx: el.attr("idx").and_then(|v| v.parse().ok()).unwrap_or(0),
        color: find_color(el),
    })
}

fn inner_fill(el: Option<&XmlElement>) -> Option<Fill> {
    el.and_then(|f| f.elements().find(|e| is_fill(&e.name)))
        .and_then(parse_fill)
}

fn on_off(v: Option<&str>) -> Option<bool> {
    match v {
        Some("on") => Some(true),
        Some("off") => Some(false),
        _ => None,
    }
}

/// Parse `a:tblStyle`.
pub fn parse_style(el: &XmlElement) -> TableStyle {
    let mut st = TableStyle {
        id: el.attr("styleId").unwrap_or_default().to_owned(),
        name: el.attr("styleName").unwrap_or_default().to_owned(),
        parts: Vec::new(),
        background: Background::default(),
    };
    for part in el.elements() {
        if part.local() == "tblBg" {
            st.background = Background {
                fill: inner_fill(part.child("a:fill")),
                fill_ref: style_ref(part.child("a:fillRef")),
                effects: part
                    .child("a:effect")
                    .and_then(|e| e.child("a:effectLst"))
                    .map(parse_effects)
                    .unwrap_or_default(),
                effect_ref: style_ref(part.child("a:effectRef")),
            };
            continue;
        }
        if part.local() == "extLst" {
            continue;
        }
        let mut ps = PartStyle::default();
        if let Some(tx) = part.child("a:tcTxStyle") {
            ps.bold = on_off(tx.attr("b"));
            ps.italic = on_off(tx.attr("i"));
            ps.color = find_color(tx);
        }
        if let Some(tc) = part.child("a:tcStyle") {
            ps.fill = inner_fill(tc.child("a:fill"));
            ps.fill_ref = style_ref(tc.child("a:fillRef"));
            if let Some(b) = tc.child("a:tcBdr") {
                for (i, side) in [
                    "a:left",
                    "a:right",
                    "a:top",
                    "a:bottom",
                    "a:insideH",
                    "a:insideV",
                ]
                .iter()
                .enumerate()
                {
                    let side = b.child(side);
                    if let Some(ln) = side.and_then(|s| s.child("a:ln")) {
                        ps.borders[i] = Some(parse_line(ln));
                    }
                    ps.border_refs[i] = style_ref(side.and_then(|s| s.child("a:lnRef")));
                }
            }
        }
        st.parts.push((part.local().to_owned(), ps));
    }
    st
}

/// The banding / emphasis flags of `a:tblPr` (§21.1.3.15).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// `firstRow`: emphasise the first row.
    pub first_row: bool,
    /// `lastRow`: emphasise the last row.
    pub last_row: bool,
    /// `firstCol`: emphasise the first column.
    pub first_col: bool,
    /// `lastCol`: emphasise the last column.
    pub last_col: bool,
    /// `bandRow`: alternate row banding.
    pub band_row: bool,
    /// `bandCol`: alternate column banding.
    pub band_col: bool,
}

/// Flags and style id of a table's `a:tblPr`.
pub fn table_props(tbl_pr: Option<&XmlElement>) -> (Flags, Option<String>) {
    let Some(p) = tbl_pr else {
        return (Flags::default(), None);
    };
    let b = |n: &str| p.attr(n).is_some_and(|v| v == "1" || v == "true");
    (
        Flags {
            first_row: b("firstRow"),
            last_row: b("lastRow"),
            first_col: b("firstCol"),
            last_col: b("lastCol"),
            band_row: b("bandRow"),
            band_col: b("bandCol"),
        },
        p.child("a:tableStyleId")
            .map(|e| e.text().trim().to_owned()),
    )
}

/// What is behind the cells of a table with these §21.1.3.15 tblPr, and its effects: its own,
/// else those of its style.
pub fn table_look(
    pres: &Presentation,
    theme: Option<&Theme>,
    tbl_pr: Option<&XmlElement>,
) -> Background {
    let mut bg = table_props(tbl_pr)
        .1
        .filter(|id| !id.is_empty())
        .map(|id| resolve(pres, theme, &id).background)
        .unwrap_or_default();
    if let Some(f) = inner_fill(tbl_pr) {
        bg.fill = Some(f);
    }
    if let Some(e) = tbl_pr.and_then(|p| p.child("a:effectLst")) {
        bg.effects = parse_effects(e);
    }
    bg
}

/// Styles defined by the deck's table styles part.
pub fn deck_styles(pres: &Presentation) -> Vec<TableStyle> {
    let Some(data) = pres.part_data(TABLE_STYLES_PART) else {
        return Vec::new();
    };
    let Ok(root) = bo_drawingml::dom::parse(data, TABLE_STYLES_PART) else {
        return Vec::new();
    };
    root.elements()
        .filter(|e| e.local() == "tblStyle")
        .map(parse_style)
        .collect()
}

/// Ids of BlueSlide's built-in styles: one per accent colour (accent1..6).
pub const BUILTIN_IDS: [&str; 6] = [
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000001}",
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000002}",
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000003}",
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000004}",
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000005}",
    "{B5A1D7E2-1C0B-4E4A-9B51-0B5D1E000006}",
];

/// Markup of built-in style `n` (0-based accent), in the §20.1.4.2.26 tblStyle schema.
pub fn builtin_xml(n: usize) -> String {
    let accent = format!("accent{}", n % 6 + 1);
    let id = BUILTIN_IDS[n % 6];
    let ln = |w: u32, clr: &str| {
        format!(
            r#"<a:ln w="{w}" cmpd="sng"><a:solidFill><a:schemeClr val="{clr}"/></a:solidFill></a:ln>"#
        )
    };
    let thin = ln(9525, "lt1");
    format!(
        concat!(
            r#"<a:tblStyle styleId="{id}" styleName="BlueSlide {name}">"#,
            r#"<a:wholeTbl><a:tcTxStyle><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="dk1"/></a:tcTxStyle>"#,
            r#"<a:tcStyle><a:tcBdr><a:left>{thin}</a:left><a:right>{thin}</a:right><a:top>{thin}</a:top><a:bottom>{thin}</a:bottom>"#,
            r#"<a:insideH>{thin}</a:insideH><a:insideV>{thin}</a:insideV></a:tcBdr>"#,
            r#"<a:fill><a:solidFill><a:schemeClr val="{accent}"><a:tint val="15000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>"#,
            r#"<a:band1H><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="{accent}"><a:tint val="32000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1H>"#,
            r#"<a:band2H><a:tcStyle><a:tcBdr/></a:tcStyle></a:band2H>"#,
            r#"<a:band1V><a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="{accent}"><a:tint val="32000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:band1V>"#,
            r#"<a:band2V><a:tcStyle><a:tcBdr/></a:tcStyle></a:band2V>"#,
            r#"<a:lastCol><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle>"#,
            r#"<a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="{accent}"><a:shade val="75000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:lastCol>"#,
            r#"<a:firstCol><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle>"#,
            r#"<a:tcStyle><a:tcBdr/><a:fill><a:solidFill><a:schemeClr val="{accent}"><a:shade val="75000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:firstCol>"#,
            r#"<a:lastRow><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle>"#,
            r#"<a:tcStyle><a:tcBdr><a:top>{thick}</a:top></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="{accent}"><a:shade val="75000"/></a:schemeClr></a:solidFill></a:fill></a:tcStyle></a:lastRow>"#,
            r#"<a:firstRow><a:tcTxStyle b="on"><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="lt1"/></a:tcTxStyle>"#,
            r#"<a:tcStyle><a:tcBdr><a:bottom>{thick}</a:bottom></a:tcBdr><a:fill><a:solidFill><a:schemeClr val="{accent}"/></a:solidFill></a:fill></a:tcStyle></a:firstRow>"#,
            r#"</a:tblStyle>"#
        ),
        id = id,
        name = n % 6 + 1,
        accent = accent,
        thin = thin,
        thick = ln(28575, "lt1"),
    )
}

/// Built-in style `n` parsed.
pub fn builtin(n: usize) -> TableStyle {
    parse_xml(&builtin_xml(n))
}

fn parse_xml(style: &str) -> TableStyle {
    let xml = format!(
        r#"<a:root xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{style}</a:root>"#
    );
    bo_drawingml::dom::parse(xml.as_bytes(), "/builtin")
        .ok()
        .and_then(|r| r.child("a:tblStyle").map(parse_style))
        .unwrap_or_default()
}

/// Markup of the predefined or built-in style with this id.
pub fn known_xml(id: &str) -> Option<String> {
    if let Some(p) = crate::table_presets::preset(id) {
        return Some(p.xml());
    }
    BUILTIN_IDS.iter().position(|b| *b == id).map(builtin_xml)
}

/// The style a table uses: defined by the deck, else predefined or built in (unknown ids
/// use the first built-in style); its references into `theme` are resolved.
pub fn resolve(pres: &Presentation, theme: Option<&Theme>, id: &str) -> TableStyle {
    deck_styles(pres)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case(id))
        .or_else(|| known_xml(id).map(|x| parse_xml(&x)))
        .unwrap_or_else(|| builtin(0))
        .in_theme(theme)
}

/// Style of a new table: the deck's default one (§20.1.4.2.27 tblStyleLst `def`) when it can
/// be drawn, else the usual one.
pub fn default_id(pres: &Presentation) -> String {
    pres.part_data(TABLE_STYLES_PART)
        .and_then(|d| bo_drawingml::dom::parse(d, TABLE_STYLES_PART).ok())
        .and_then(|r| r.attr("def").map(str::to_owned))
        .filter(|id| known_xml(id).is_some() || deck_styles(pres).iter().any(|s| s.id == *id))
        .unwrap_or_else(|| crate::table_presets::MEDIUM_2_ACCENT_1.to_owned())
}

/// Cell region of a table part: first/last row, first/last column.
type Region = (usize, usize, usize, usize);

/// Fill, text colour, bold, italic and borders (left, right, top, bottom) of a cell.
pub type CellLook = (
    Option<Fill>,
    Option<Color>,
    Option<bool>,
    Option<bool>,
    [Option<Line>; 4],
);

/// Effective style of cell (r, c) of a `rows × cols` table: fill, text
/// colour, bold, italic and borders (left, right, top, bottom).
pub fn cell_style(
    st: &TableStyle,
    f: Flags,
    r: usize,
    c: usize,
    rows: usize,
    cols: usize,
) -> CellLook {
    let last_r = rows.saturating_sub(1);
    let last_c = cols.saturating_sub(1);
    // Parts in increasing priority, each with the region it covers (r0, r1, c0, c1).
    let mut parts: Vec<(&str, Region)> = vec![("wholeTbl", (0, last_r, 0, last_c))];
    let body_r0 = usize::from(f.first_row);
    let body_c0 = usize::from(f.first_col);
    if f.band_col && c >= body_c0 && !(f.last_col && c == last_c) {
        let k = c - body_c0;
        parts.push((
            if k.is_multiple_of(2) {
                "band1V"
            } else {
                "band2V"
            },
            (0, last_r, c, c),
        ));
    }
    if f.band_row && r >= body_r0 && !(f.last_row && r == last_r) {
        let k = r - body_r0;
        parts.push((
            if k.is_multiple_of(2) {
                "band1H"
            } else {
                "band2H"
            },
            (r, r, 0, last_c),
        ));
    }
    if f.last_col && c == last_c {
        parts.push(("lastCol", (0, last_r, c, c)));
    }
    if f.first_col && c == 0 {
        parts.push(("firstCol", (0, last_r, 0, 0)));
    }
    if f.last_row && r == last_r {
        parts.push(("lastRow", (r, r, 0, last_c)));
        if f.last_col && c == last_c {
            parts.push(("seCell", (r, r, c, c)));
        }
        if f.first_col && c == 0 {
            parts.push(("swCell", (r, r, 0, 0)));
        }
    }
    if f.first_row && r == 0 {
        parts.push(("firstRow", (0, 0, 0, last_c)));
        if f.last_col && c == last_c {
            parts.push(("neCell", (0, 0, c, c)));
        }
        if f.first_col && c == 0 {
            parts.push(("nwCell", (0, 0, 0, 0)));
        }
    }
    let mut fill = None;
    let mut color = None;
    let mut bold = None;
    let mut italic = None;
    let mut b: [Option<Line>; 4] = Default::default();
    for (name, (r0, r1, c0, c1)) in parts {
        let Some(p) = st.part(name) else { continue };
        if p.fill.is_some() {
            fill.clone_from(&p.fill);
        }
        if p.color.is_some() {
            color.clone_from(&p.color);
        }
        if p.bold.is_some() {
            bold = p.bold;
        }
        if p.italic.is_some() {
            italic = p.italic;
        }
        // left/right/top/bottom at the region's edges, insideH/insideV between cells.
        let pick = |edge: bool, outer: usize, inner: usize| {
            if edge {
                p.borders[outer].clone()
            } else {
                p.borders[inner].clone()
            }
        };
        let sides = [
            pick(c == c0, 0, 5),
            pick(c == c1, 1, 5),
            pick(r == r0, 2, 4),
            pick(r == r1, 3, 4),
        ];
        for (dst, src) in b.iter_mut().zip(sides) {
            if src.is_some() {
                *dst = src;
            }
        }
    }
    (fill, color, bold, italic, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_style_bands_and_header() {
        let st = builtin(0);
        assert_eq!(st.id, BUILTIN_IDS[0]);
        assert!(st.part("firstRow").is_some() && st.part("band1H").is_some());
        let f = Flags {
            first_row: true,
            band_row: true,
            ..Flags::default()
        };
        let (hf, hc, hb, _, hb4) = cell_style(&st, f, 0, 1, 4, 3);
        assert!(matches!(hf, Some(Fill::Solid(_))));
        assert_eq!(hb, Some(true));
        assert!(hc.is_some());
        assert!(hb4[3].as_ref().is_some_and(|l| l.w == Some(28575)));
        let (f1, _, b1, _, _) = cell_style(&st, f, 1, 0, 4, 3);
        let (f2, _, _, _, _) = cell_style(&st, f, 2, 0, 4, 3);
        assert_ne!(f1, f2, "banded rows alternate");
        assert_eq!(b1, None);
        // Without the header flag the first row is a body row.
        let (_, _, b0, _, _) = cell_style(&st, Flags::default(), 0, 0, 4, 3);
        assert_eq!(b0, None);
    }

    #[test]
    fn every_predefined_style_can_be_read_back() {
        let mut ids = std::collections::BTreeSet::new();
        for p in crate::table_presets::PRESETS {
            assert!(ids.insert(p.id), "{} twice", p.id);
            let st = parse_xml(&p.xml());
            assert_eq!((st.id.as_str(), st.name.clone()), (p.id, p.name()));
            assert!(st.part("wholeTbl").is_some(), "{}", p.id);
        }
        assert_eq!(ids.len(), 74);
    }

    #[test]
    fn references_take_the_lines_of_the_theme_in_their_own_colour() {
        let id = crate::table_presets::PRESETS
            .iter()
            .find(|p| p.family == crate::table_presets::Family::Light2 && p.accent == 3)
            .map(|p| p.id)
            .expect("style");
        let mut theme = Theme::default();
        theme.formats.line_styles = vec![Line {
            w: Some(6350),
            fill: Some(Fill::Solid(Color::scheme("phClr"))),
            ..Line::default()
        }];
        let st = resolve(&Presentation::default(), Some(&theme), id);
        let top = st.part("wholeTbl").and_then(|p| p.borders[2].clone());
        let top = top.expect("line");
        assert_eq!(top.w, Some(6350));
        assert_eq!(top.fill, Some(Fill::Solid(Color::scheme("accent3"))));
    }
}
