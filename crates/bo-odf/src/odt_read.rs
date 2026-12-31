//! `.odt` reader → [`bo_model::Document`].

use crate::dom::{self, Element, Node};
use crate::ns::{FO, LOEXT, OFFICE, STYLE, SVG, TABLE, TEXT};
use crate::odt_fields as fields;
use crate::package::OdfPackage;
use crate::units::{parse_percent, parse_text_length as parse_length};
use crate::{OdfError, Result, MIME_ODT};
use bo_model::{
    AbstractNum, Alignment, Anchor, Block, Border, Borders, Cell, CellProps, CellVAlign, Color,
    Document, Emu, HalfPoints, HeightRule, Image, Level, LineSpacing, Num, NumFormat, NumRef,
    Numbering, PageSetup, ParaProps, Paragraph, Row, RowProps, Run, RunContent, RunProps, Section,
    TabAlign, TabLeader, TabStop, Table, TableProps, Twips, Underline, VMerge, VertAlign, Wrap,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Most common paragraph styles kept as styles of the document.
const MAX_COMMON_STYLES: usize = 4096;
/// Maximum `style:parent-style-name` chain followed.
const MAX_STYLE_DEPTH: usize = 32;

/// A `style:drop-cap` (ODF 1.3 Part 3, §17.9).
#[derive(Debug, Clone, Default)]
struct DropCapDef {
    /// §20.249 style:length: characters dropped (`None`: the first word).
    length: Option<usize>,
    /// §20.250 style:lines.
    lines: u8,
    /// §20.248 style:distance.
    distance: Twips,
    /// §20.304 style:style-name: text style of the dropped letters.
    style: Option<String>,
}

fn drop_cap_def(e: &Element) -> Option<DropCapDef> {
    let lines: u8 = e
        .attr(STYLE, "lines")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let length = match e.attr(STYLE, "length") {
        Some("word") => None,
        l => Some(l.and_then(|n| n.parse::<usize>().ok()).unwrap_or(1)),
    };
    // One line or no letters: no drop cap.
    if lines < 2 || length == Some(0) {
        return None;
    }
    Some(DropCapDef {
        length: length.map(|n| n.min(255)),
        lines: lines.min(10),
        distance: e
            .attr(STYLE, "distance")
            .and_then(parse_length)
            .unwrap_or_default(),
        style: e.attr(STYLE, "style-name").map(str::to_owned),
    })
}

/// A style as declared (ODF 1.3 Part 3, §16.2 `style:style`).
#[derive(Debug, Clone, Default)]
struct StyleDef {
    parent: Option<String>,
    /// §19 style:display-name.
    display: Option<String>,
    /// §19 style:next-style-name.
    next: Option<String>,
    /// §19 style:list-style-name and style:list-level (from 0).
    list: Option<(String, u8)>,
    para: ParaProps,
    /// §17.7 style:tab-stops, counted from the paragraph's indent.
    tabs: Option<Vec<TabStop>>,
    text: RunProps,
    master_page: Option<String>,
    /// fo:break-after="page" (§20.191).
    /// §20.184 fo:break-after: the break it puts after the paragraph.
    break_after: Option<RunContent>,
    /// §20.195 fo:hyphenate.
    hyphenate: Option<bool>,
    /// §20.322 style:page-number: the page number the master page starts with.
    page_number: Option<u32>,
    /// §20.334 text:line-number: line numbering restarts at this number.
    line_number: Option<u32>,
    /// §17.9 style:drop-cap.
    drop_cap: Option<DropCapDef>,
    /// Properties of the table, column, row and cell families.
    table: TableBits,
}

/// What a table, column, row or cell style sets (ODF 1.3 Part 3, §17.15–§17.18).
#[derive(Debug, Clone, Default)]
struct TableBits {
    /// §20.426 style:width of the table.
    width: Option<bo_model::TableWidth>,
    /// §20.404.7 style:writing-mode="rl-tb" of the table.
    right_to_left: bool,
    /// §20.404.6 style:writing-mode of a cell.
    direction: Option<bo_model::TextDirection>,
    /// §20.389 table:align.
    align: Option<Alignment>,
    /// fo:margin-left of the table.
    indent: Option<Twips>,
    /// §20.272 style:column-width.
    column_width: Option<Twips>,
    /// §20.344 style:min-row-height / §20.346 style:row-height.
    row_height: Option<(Twips, HeightRule)>,
    /// §20.200 fo:keep-together="always" of a row.
    keep_together: bool,
    /// §20.175 fo:background-color of a cell.
    background: Option<Color>,
    /// §20.386 style:vertical-align of a cell.
    v_align: Option<CellVAlign>,
    /// §20.176 fo:border(-top|-bottom|-left|-right) of a cell.
    borders: Option<Borders>,
    /// §20.218 fo:padding-left / -right / -top / -bottom of a cell.
    cell_padding: Option<[Twips; 4]>,
    /// §20.186 fo:clip of a graphic style.
    clip: Option<String>,
    /// §20.300 style:ruby-align of a ruby style.
    ruby_align: Option<String>,
    /// §20.380 style:wrap of a graphic style.
    wrap: Option<String>,
    /// §20.363 style:run-through of a graphic style.
    run_through: Option<String>,
    /// §20.304 style:horizontal-rel / §20.387 style:vertical-rel of a graphic style.
    rel: (Option<String>, Option<String>),
    /// fo:margin-top / -bottom / -left / -right of a graphic style.
    margins: [Option<Twips>; 4],
    /// §20.97 draw:fill / §20.106 draw:fill-color of a graphic style (`None`: no fill).
    fill: Option<Color>,
    /// §20.153 draw:stroke with its width and colour (`None`: no line).
    stroke: Option<(Twips, Color)>,
    /// §20.218 fo:padding-left / -top / -right / -bottom of a graphic style.
    padding: [Option<Twips>; 4],
    /// §20.168 draw:textarea-vertical-align.
    text_anchor: Option<String>,
}

/// Cell margins of a table that sets none (ECMA-376 Part 1, §17.4.42): left, right, top, bottom.
const DEFAULT_PADDING: [Twips; 4] = [Twips(108), Twips(108), Twips(0), Twips(0)];

/// §20.176 border value (`0.5pt solid #000000`); `none` / hidden → `None`.
fn border(v: &str) -> Option<Border> {
    let mut size = None;
    let mut style = "single";
    let mut color = None;
    for tok in v.split_whitespace() {
        match tok {
            "none" | "hidden" => return None,
            "solid" => style = "single",
            "double" => style = "double",
            "dotted" => style = "dotted",
            "dashed" => style = "dashed",
            "thin" => size = Some(2),
            "medium" => size = Some(8),
            "thick" => size = Some(16),
            _ => {
                if let Some(hex) = tok.strip_prefix('#') {
                    color = Color::from_hex(hex);
                } else if let Some(t) = parse_length(tok) {
                    // twips → eighths of a point
                    size = Some(u32::try_from((t.0 * 2 + 2) / 5).unwrap_or(0).max(1));
                }
            }
        }
    }
    Some(Border {
        style: style.into(),
        size: size.unwrap_or(4),
        color,
        theme: None,
        space: 0,
        shadow: false,
        frame: false,
    })
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 50 000
fn rel_width(percent: f64) -> bo_model::TableWidth {
    bo_model::TableWidth::Pct((percent * 50.0).round() as u32)
}

/// Text direction of a cell (§20.404.6 style:writing-mode).
fn cell_direction(p: &Element) -> Option<bo_model::TextDirection> {
    use bo_model::TextDirection as D;
    if let Some(d) = p.attr(crate::ns::BO, "text-direction") {
        return D::parse(d);
    }
    if p.attr(LOEXT, "writing-mode") == Some("bt-lr") {
        return Some(D::BtLr);
    }
    match p.attr(STYLE, "writing-mode")? {
        "tb-rl" | "tb" => Some(D::TbRl),
        "tb-lr" => Some(D::TbLrV),
        "bt-lr" => Some(D::BtLr),
        _ => None,
    }
}

fn table_bits(e: &Element) -> TableBits {
    let mut t = TableBits::default();
    if let Some(p) = e.child(STYLE, "table-properties") {
        // §20.340 style:rel-width, §20.426 style:width.
        t.width = match p.attr(crate::ns::BO, "width") {
            Some("auto") => None,
            Some(w) => parse_length(w).map(bo_model::TableWidth::Dxa),
            None => p
                .attr(STYLE, "rel-width")
                .and_then(|w| w.strip_suffix('%')?.trim().parse::<f64>().ok())
                .filter(|w| (0.02..=1000.0).contains(w))
                .map(rel_width)
                .or_else(|| {
                    let w = p.attr(STYLE, "width").and_then(parse_length)?;
                    (w.0 > 0).then_some(bo_model::TableWidth::Dxa(w))
                }),
        };
        t.right_to_left = p.attr(STYLE, "writing-mode") == Some("rl-tb");
        t.align = match p.attr(TABLE, "align") {
            Some("center") => Some(Alignment::Center),
            Some("right") => Some(Alignment::Right),
            _ => None,
        };
        t.indent = p
            .attr(FO, "margin-left")
            .and_then(parse_length)
            .filter(|i| i.0 != 0);
    }
    if let Some(p) = e.child(STYLE, "table-column-properties") {
        t.column_width = p.attr(STYLE, "column-width").and_then(parse_length);
    }
    if let Some(p) = e.child(STYLE, "table-row-properties") {
        t.row_height = p
            .attr(STYLE, "row-height")
            .and_then(parse_length)
            .map(|h| (h, HeightRule::Exact))
            .or_else(|| {
                p.attr(STYLE, "min-row-height")
                    .and_then(parse_length)
                    .map(|h| (h, HeightRule::AtLeast))
            });
        t.keep_together = p.attr(FO, "keep-together") == Some("always");
    }
    if let Some(p) = e.child(STYLE, "ruby-properties") {
        t.ruby_align = p.attr(STYLE, "ruby-align").map(str::to_owned);
    }
    if let Some(p) = e.child(STYLE, "graphic-properties") {
        let own = |n: &str| p.attr(STYLE, n).map(str::to_owned);
        t.wrap = own("wrap");
        t.clip = p.attr(FO, "clip").map(str::to_owned);
        t.run_through = own("run-through");
        t.rel = (own("horizontal-rel"), own("vertical-rel"));
        let m = |n: &str| p.attr(FO, n).and_then(parse_length);
        t.margins = [
            m("margin-top"),
            m("margin-bottom"),
            m("margin-left"),
            m("margin-right"),
        ];
        let draw = |n: &str| p.attr(crate::ns::DRAW, n);
        let hex = |v: Option<&str>| {
            v.and_then(|c| c.strip_prefix('#'))
                .and_then(Color::from_hex)
        };
        t.fill = match draw("fill") {
            Some("none") | None => None,
            Some(_) => hex(draw("fill-color")),
        };
        t.stroke = match draw("stroke") {
            Some("none") | None => None,
            Some(_) => Some((
                p.attr(SVG, "stroke-width")
                    .and_then(parse_length)
                    .unwrap_or_default(),
                hex(p.attr(SVG, "stroke-color")).unwrap_or(Color { r: 0, g: 0, b: 0 }),
            )),
        };
        let all = p.attr(FO, "padding").and_then(parse_length);
        let pad = |n: &str| p.attr(FO, n).and_then(parse_length).or(all);
        t.padding = [
            pad("padding-left"),
            pad("padding-top"),
            pad("padding-right"),
            pad("padding-bottom"),
        ];
        t.text_anchor = draw("textarea-vertical-align").map(str::to_owned);
    }
    if let Some(p) = e.child(STYLE, "table-cell-properties") {
        t.background = p
            .attr(FO, "background-color")
            .and_then(|c| c.strip_prefix('#'))
            .and_then(Color::from_hex);
        t.direction = cell_direction(p);
        t.v_align = match p.attr(STYLE, "vertical-align") {
            Some("top") => Some(CellVAlign::Top),
            Some("middle") => Some(CellVAlign::Center),
            Some("bottom") => Some(CellVAlign::Bottom),
            _ => None,
        };
        let all = p.attr(FO, "border").and_then(border);
        let side = |n: &str| p.attr(FO, n).map_or_else(|| all.clone(), border);
        let b = Borders {
            top: side("border-top"),
            bottom: side("border-bottom"),
            left: side("border-left"),
            right: side("border-right"),
            ..Borders::default()
        };
        if b != Borders::default() {
            t.borders = Some(b);
        }
        let pad = |n: &str| {
            p.attr(FO, n)
                .or_else(|| p.attr(FO, "padding"))
                .and_then(parse_length)
        };
        if let (Some(l), Some(r), Some(top), Some(bottom)) = (
            pad("padding-left"),
            pad("padding-right"),
            pad("padding-top"),
            pad("padding-bottom"),
        ) {
            t.cell_padding = Some([l, r, top, bottom]);
        }
    }
    t
}

#[derive(Debug, Default)]
struct Styles {
    /// (family, name) → definition.
    defs: HashMap<(String, String), StyleDef>,
    /// font-face name → family (§16.23 `style:font-face`).
    fonts: HashMap<String, String>,
    /// Common paragraph styles in file order.
    common: Vec<(String, StyleDef)>,
    /// Common text styles in order, and their ids as character styles of the model.
    common_text: Vec<(String, StyleDef)>,
    text_ids: HashMap<String, String>,
    /// Common paragraph style name → its id in `sheet`.
    ids: HashMap<String, String>,
    sheet: bo_model::StyleSheet,
    page_layouts: HashMap<String, PageLayout>,
    /// master page name → page layout name.
    masters: Vec<(String, String)>,
    default_para: ParaProps,
    /// Tab stops of the default paragraph style, counted from its indent.
    default_tabs: Vec<TabStop>,
    /// Some paragraph style has tab stops.
    any_tabs: bool,
    default_text: RunProps,
    /// `text:list-style` name → its levels (§16.30) with the text style of each label.
    lists: HashMap<String, Vec<(Level, Option<String>)>>,
    /// Section style name → its columns (§17.11 `style:section-properties`).
    section_columns: HashMap<String, RawColumns>,
    /// Automatic hyphenation (§20.195 fo:hyphenate of the default style).
    hyphenation: bo_model::Hyphenation,
    /// Numbering of the common styles: list style → numbering instance id, definitions.
    list_ids: HashMap<String, i32>,
    numbering: Numbering,
}

/// `style:tab-stops` (ODF 1.3 Part 3, §17.7, §17.8), at most 200.
fn tab_stops(e: &Element) -> Option<Vec<TabStop>> {
    let stops = e.child(STYLE, "tab-stops")?;
    let stop = |t: &Element| {
        Some(TabStop {
            pos: t.attr(STYLE, "position").and_then(parse_length)?,
            align: match t.attr(STYLE, "type") {
                Some("center") => TabAlign::Center,
                Some("right") => TabAlign::Right,
                Some("char") => TabAlign::Decimal,
                _ => TabAlign::Left,
            },
            leader: match (t.attr(STYLE, "leader-text"), t.attr(STYLE, "leader-style")) {
                (Some("." | "·" | "…"), _) => TabLeader::Dot,
                (Some("_"), _) | (_, Some("solid")) => TabLeader::Underscore,
                (_, None | Some("none")) => TabLeader::None,
                (Some("-"), _) | (_, Some("dash" | "long-dash")) => TabLeader::Hyphen,
                _ => TabLeader::Dot,
            },
        })
    };
    let mut tabs: Vec<TabStop> = stops
        .children_named(STYLE, "tab-stop")
        .take(200)
        .filter_map(stop)
        .collect();
    tabs.sort_by_key(|t| t.pos);
    tabs.dedup_by_key(|t| t.pos);
    Some(tabs)
}

/// The tab stops that turn the inherited `base` into `tabs` (ECMA-376 Part 1, §17.3.1.38:
/// stops add to the inherited ones, `clear` removes one), `None` when they are the same.
fn own_tabs(tabs: &[TabStop], base: &[TabStop]) -> Option<Vec<TabStop>> {
    let mut own: Vec<TabStop> = tabs.iter().filter(|t| !base.contains(t)).copied().collect();
    own.extend(
        base.iter()
            .filter(|b| tabs.iter().all(|t| t.pos != b.pos))
            .map(|b| TabStop {
                align: TabAlign::Clear,
                leader: TabLeader::None,
                ..*b
            }),
    );
    own.sort_by_key(|t| t.pos);
    (!own.is_empty()).then_some(own)
}

/// The number format of a `style:num-format` (ODF 1.3 Part 3, §19.500).
fn num_format(v: Option<&str>) -> NumFormat {
    match v {
        Some("a") => NumFormat::LowerLetter,
        Some("A") => NumFormat::UpperLetter,
        Some("i") => NumFormat::LowerRoman,
        Some("I") => NumFormat::UpperRoman,
        Some("") => NumFormat::None,
        _ => NumFormat::Decimal,
    }
}

/// Note properties of a `text:notes-configuration` (§16.29).
fn note_props(e: &Element) -> bo_model::NoteProps {
    bo_model::NoteProps {
        fmt: e.attr(STYLE, "num-format").map(|f| num_format(Some(f))),
        start: e
            .attr(TEXT, "start-value")
            .and_then(|v| v.parse::<u32>().ok())
            .map(|v| v.saturating_add(1)),
        restart: match e.attr(TEXT, "start-numbering-at") {
            Some("document") => Some(bo_model::NoteRestart::Continuous),
            Some("chapter") => Some(bo_model::NoteRestart::EachSect),
            Some("page") => Some(bo_model::NoteRestart::EachPage),
            _ => None,
        },
        ..bo_model::NoteProps::default()
    }
}

/// Levels of a `text:list-style` (ODF 1.3 Part 3, §16.30–§16.32) as list levels of the model.
fn list_levels(style: &Element) -> Vec<(Level, Option<String>)> {
    let mut levels = Vec::new();
    for c in style.elements() {
        let Some(ilvl) = c
            .attr(TEXT, "level")
            .and_then(|l| l.parse::<u8>().ok())
            .filter(|l| (1..=9).contains(l))
            .map(|l| l - 1)
        else {
            continue;
        };
        let props = c.child(STYLE, "list-level-properties");
        let label = props.and_then(|p| p.child(STYLE, "list-level-label-alignment"));
        let len = |e: Option<&Element>, ns: &str, n: &str| {
            e.and_then(|e| e.attr(ns, n)).and_then(parse_length)
        };
        // §19.880 label alignment; older files: §19.881 space-before + min-label-width.
        let (left, first) = if label.is_some() {
            (len(label, FO, "margin-left"), len(label, FO, "text-indent"))
        } else {
            let before = len(props, TEXT, "space-before").unwrap_or_default();
            let width = len(props, TEXT, "min-label-width").unwrap_or_default();
            (Some(Twips(before.0 + width.0)), Some(Twips(-width.0)))
        };
        let suffix = match label.and_then(|l| l.attr(TEXT, "label-followed-by")) {
            Some("space") => "space",
            Some("nothing") => "nothing",
            _ => "tab",
        };
        let (format, text, start) = if c.is(TEXT, "list-level-style-number") {
            let format = num_format(c.attr(STYLE, "num-format"));
            let shown = c
                .attr(TEXT, "display-levels")
                .and_then(|d| d.parse::<u8>().ok())
                .unwrap_or(1)
                .clamp(1, ilvl + 1);
            let numbers: Vec<String> = (ilvl + 2 - shown..=ilvl + 1)
                .map(|k| format!("%{k}"))
                .collect();
            let text = format!(
                "{}{}{}",
                c.attr(STYLE, "num-prefix").unwrap_or_default(),
                numbers.join("."),
                c.attr(STYLE, "num-suffix").unwrap_or_default()
            );
            let start = c
                .attr(TEXT, "start-value")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(1);
            (format, text, start)
        } else {
            let bullet = c
                .attr(TEXT, "bullet-char")
                .and_then(|b| b.chars().next())
                .unwrap_or('•');
            (NumFormat::Bullet, bullet.to_string(), 1)
        };
        let label_style = c.attr(TEXT, "style-name").map(str::to_owned);
        levels.push((
            Level {
                ilvl,
                start,
                format,
                text,
                align: Alignment::Left,
                ppr: ParaProps {
                    // §19.836 text:list-tab-stop-position away from the text's indent
                    tabs: len(label, TEXT, "list-tab-stop-position")
                        .filter(|t| suffix == "tab" && t.0 > 0 && Some(*t) != left)
                        .map(|pos| {
                            vec![TabStop {
                                pos,
                                align: TabAlign::Left,
                                leader: TabLeader::None,
                            }]
                        }),
                    indent_left: left.filter(|t| t.0 != 0),
                    indent_first_line: first.filter(|t| t.0 != 0),
                    ..ParaProps::default()
                },
                rpr: RunProps::default(),
                restart: c
                    .attr(crate::ns::BO, "restart")
                    .and_then(|v| v.parse().ok()),
                suffix: suffix.into(),
                pstyle: None,
                is_lgl: c.attr(crate::ns::BO, "legal") == Some("true"),
                picture: None,
            },
            label_style,
        ));
    }
    levels
}

impl Styles {
    fn collect_fonts(&mut self, root: &Element) {
        if let Some(decls) = root.child(OFFICE, "font-face-decls") {
            for f in decls.children_named(STYLE, "font-face") {
                if let (Some(name), Some(family)) =
                    (f.attr(STYLE, "name"), f.attr(SVG, "font-family"))
                {
                    let family = family.trim_matches(|c| c == '\'' || c == '"').to_owned();
                    self.fonts.insert(name.to_owned(), family);
                }
            }
        }
    }

    fn collect(&mut self, container: &Element, common: bool) {
        for e in container.elements() {
            if e.is(STYLE, "style") {
                let (Some(name), Some(family)) = (e.attr(STYLE, "name"), e.attr(STYLE, "family"))
                else {
                    continue;
                };
                if family == "section" {
                    if let Some(c) = e
                        .child(STYLE, "section-properties")
                        .and_then(|p| p.child(STYLE, "columns"))
                    {
                        self.section_columns
                            .insert(name.to_owned(), RawColumns::parse(c));
                    }
                    continue;
                }
                let def = StyleDef {
                    parent: e.attr(STYLE, "parent-style-name").map(str::to_owned),
                    display: e.attr(STYLE, "display-name").map(str::to_owned),
                    next: e.attr(STYLE, "next-style-name").map(str::to_owned),
                    list: e
                        .attr(STYLE, "list-style-name")
                        .filter(|n| !n.is_empty())
                        .map(|n| {
                            let level = e
                                .attr(STYLE, "list-level")
                                .and_then(|l| l.parse::<u8>().ok())
                                .filter(|l| (1..=9).contains(l));
                            (n.to_owned(), level.unwrap_or(1) - 1)
                        }),
                    para: e
                        .child(STYLE, "paragraph-properties")
                        .map(para_props)
                        .unwrap_or_default(),
                    tabs: e.child(STYLE, "paragraph-properties").and_then(tab_stops),
                    text: e
                        .child(STYLE, "text-properties")
                        .map(|t| text_props(t, &self.fonts))
                        .unwrap_or_default(),
                    master_page: e
                        .attr(STYLE, "master-page-name")
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                    break_after: match e
                        .child(STYLE, "paragraph-properties")
                        .and_then(|p| p.attr(FO, "break-after"))
                    {
                        Some("page") => Some(RunContent::PageBreak),
                        Some("column") => Some(RunContent::ColumnBreak),
                        _ => None,
                    },
                    hyphenate: e
                        .child(STYLE, "text-properties")
                        .and_then(|t| t.attr(FO, "hyphenate"))
                        .map(|h| h == "true"),
                    drop_cap: e
                        .child(STYLE, "paragraph-properties")
                        .and_then(|p| p.child(STYLE, "drop-cap"))
                        .and_then(drop_cap_def),
                    line_number: e
                        .child(STYLE, "paragraph-properties")
                        .and_then(|p| p.attr(TEXT, "line-number"))
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| *n > 0),
                    page_number: e
                        .child(STYLE, "paragraph-properties")
                        .or_else(|| e.child(STYLE, "table-properties"))
                        .and_then(|p| p.attr(STYLE, "page-number"))
                        .and_then(|n| n.parse::<u32>().ok()),
                    table: table_bits(e),
                };
                self.any_tabs |= def.tabs.as_ref().is_some_and(|t| !t.is_empty());
                if common && family == "paragraph" && self.common.len() < MAX_COMMON_STYLES {
                    let mut def = def.clone();
                    // §19 style:default-outline-level
                    def.para.outline_level = e
                        .attr(STYLE, "default-outline-level")
                        .and_then(|n| n.parse::<u8>().ok())
                        .filter(|n| (1..=9).contains(n))
                        .map(|n| n - 1);
                    self.common.push((name.to_owned(), def));
                }
                if common && family == "text" && self.common_text.len() < MAX_COMMON_STYLES {
                    self.common_text.push((name.to_owned(), def.clone()));
                }
                self.defs.insert((family.to_owned(), name.to_owned()), def);
            } else if e.is(STYLE, "default-style") && e.attr(STYLE, "family") == Some("paragraph") {
                if let Some(p) = e.child(STYLE, "paragraph-properties") {
                    let mut own = para_props(p);
                    // Controlled widows are what the model takes for granted.
                    own.widow_control = own.widow_control.filter(|w| !w);
                    self.default_para = own.inherit(&self.default_para);
                    self.hyphenation.consecutive_limit = p
                        .attr(FO, "hyphenation-ladder-count")
                        .and_then(|n| n.parse().ok());
                    self.hyphenation.zone =
                        p.attr(LOEXT, "hyphenation-zone").and_then(parse_length);
                    if let Some(t) = tab_stops(p) {
                        self.any_tabs |= !t.is_empty();
                        self.default_tabs = t;
                    }
                }
                if let Some(t) = e.child(STYLE, "text-properties") {
                    self.default_text = text_props(t, &self.fonts).inherit(&self.default_text);
                    self.hyphenation.auto = t.attr(FO, "hyphenate") == Some("true");
                    self.hyphenation.no_caps = t.attr(LOEXT, "hyphenation-no-caps") == Some("true");
                }
            } else if e.is(TEXT, "list-style") {
                if let Some(name) = e.attr(STYLE, "name") {
                    self.lists.insert(name.to_owned(), list_levels(e));
                }
            } else if e.is(STYLE, "page-layout") {
                if let Some(name) = e.attr(STYLE, "name") {
                    self.page_layouts.insert(name.to_owned(), page_layout(e));
                }
            }
        }
    }

    /// §20.195 fo:hyphenate: a document with hyphenated text hyphenates automatically (ECMA-376
    /// Part 1, §17.15.1.10), the styles that do not are left out of it (§17.3.1.34).
    fn hyphenation(&mut self) {
        let on = |d: &StyleDef| d.hyphenate == Some(true);
        if !self.hyphenation.auto {
            if !self.defs.values().any(on) {
                return;
            }
            self.hyphenation.auto = true;
            self.default_para.suppress_auto_hyphens = Some(true);
        }
        for d in self
            .defs
            .values_mut()
            .chain(self.common.iter_mut().map(|(_, d)| d))
        {
            d.para.suppress_auto_hyphens = d.hyphenate.map(|h| !h);
        }
    }

    /// The common paragraph styles as styles of the model. A package with nothing but an empty
    /// "Standard" has none.
    fn build_sheet(&mut self) {
        self.hyphenation();
        let plain = |d: &StyleDef| {
            d.para == ParaProps::default()
                && d.text == RunProps::default()
                && d.next.is_none()
                && d.tabs.as_ref().is_none_or(Vec::is_empty)
                && d.list.is_none()
        };
        self.default_para.tabs = own_tabs(&self.tabs(None, None), &[]);
        if self.common.iter().all(|(n, d)| n == "Standard" && plain(d)) {
            return;
        }
        // "Standard" first: it takes the id "Normal".
        self.common.sort_by_key(|(n, _)| n != "Standard");
        let mut used = std::collections::HashSet::new();
        let mut names = Vec::new();
        for (name, def) in &self.common {
            let display = def
                .display
                .clone()
                .unwrap_or_else(|| crate::styles::decoded(name));
            let (id, shown) = crate::styles::model_name(name, &display, &mut used);
            self.ids.entry(name.clone()).or_insert_with(|| id.clone());
            names.push((id, shown));
        }
        for ((name, def), (id, shown)) in self.common.iter().zip(names) {
            let mut s = bo_model::Style::new(&id, &shown, bo_model::StyleKind::Paragraph);
            s.is_default = name == "Standard";
            s.based_on = def.parent.as_ref().and_then(|p| self.ids.get(p)).cloned();
            s.next = def.next.as_ref().and_then(|p| self.ids.get(p)).cloned();
            s.custom = crate::styles::is_custom(&shown);
            s.quick = !matches!(shown.as_str(), "header" | "footer");
            s.ppr = def.para.clone();
            if self.any_tabs {
                let parent = def.parent.as_deref().filter(|p| self.ids.contains_key(*p));
                s.ppr.tabs = own_tabs(&self.tabs(Some(name), None), &self.tabs(parent, None));
            }
            s.rpr = def.text.clone();
            self.sheet.styles.push(s);
        }
        // Lists of the styles, each level linked to its first style (§17.9.23 pStyle).
        let (mut ids, mut numbering) = (HashMap::new(), Numbering::default());
        for (name, def) in &self.common {
            let Some((list, ilvl)) = &def.list else {
                continue;
            };
            let Some(num_id) = self.list_id(list, &mut ids, &mut numbering) else {
                continue;
            };
            let (Some(id), ilvl) = (self.ids.get(name), *ilvl) else {
                continue;
            };
            if let Some(s) = self.sheet.styles.iter_mut().find(|s| s.id == *id) {
                s.ppr.num = Some(NumRef { num_id, ilvl });
            }
            let level = numbering
                .abstracts
                .iter_mut()
                .filter(|a| a.id == num_id)
                .flat_map(|a| &mut a.levels)
                .find(|l| l.ilvl == ilvl);
            if let Some(l) = level.filter(|l| l.pstyle.is_none()) {
                l.pstyle = Some(id.clone());
            }
        }
        self.list_ids = ids;
        self.numbering = numbering;
    }

    /// Tab stops of the paragraph style `name` counted from the margin; its indent is
    /// `left` when it does not set one.
    fn tabs(&self, name: Option<&str>, left: Option<Twips>) -> Vec<TabStop> {
        let mut tabs = None;
        let mut indent = None;
        let mut cur = name;
        for _ in 0..MAX_STYLE_DEPTH {
            let Some(def) = cur.and_then(|n| self.defs.get(&("paragraph".into(), n.into()))) else {
                break;
            };
            tabs = tabs.or(def.tabs.as_ref());
            indent = indent.or(def.para.indent_left);
            cur = def.parent.as_deref();
        }
        let left = indent
            .or(left)
            .or(self.default_para.indent_left)
            .unwrap_or_default();
        tabs.unwrap_or(&self.default_tabs)
            .iter()
            .map(|t| TabStop {
                pos: Twips(t.pos.0.saturating_add(left.0)),
                ..*t
            })
            .collect()
    }

    /// The numbering instance of a list style (`L<n>` keeps id n), defined from the style's
    /// levels the first time.
    fn list_id(
        &self,
        name: &str,
        ids: &mut HashMap<String, i32>,
        numbering: &mut Numbering,
    ) -> Option<i32> {
        if let Some(id) = ids.get(name) {
            return Some(*id);
        }
        let levels = self.lists.get(name)?;
        let wanted = name
            .strip_prefix('L')
            .and_then(|n| n.parse::<i32>().ok())
            .filter(|n| *n > 0 && !ids.values().any(|v| v == n));
        let id = wanted.unwrap_or_else(|| ids.values().max().copied().unwrap_or(0) + 1);
        ids.insert(name.to_owned(), id);
        let levels = levels
            .iter()
            .map(|(l, label)| {
                let mut l = l.clone();
                if label.is_some() {
                    l.rpr = self.resolve("text", label.as_deref()).text;
                }
                l
            })
            .collect();
        numbering.abstracts.push(AbstractNum { id, levels });
        numbering.nums.push(Num {
            id,
            abstract_id: id,
            start_overrides: Vec::new(),
        });
        Some(id)
    }

    /// The common text styles as character styles of the model.
    fn build_text_styles(&mut self) {
        // Paragraph styles have their ids already: an id is used once in a document.
        let mut used = self.ids.values().cloned().collect();
        let mut styles = Vec::new();
        for (name, def) in &self.common_text {
            let display = def
                .display
                .clone()
                .unwrap_or_else(|| crate::styles::decoded(name));
            let (id, shown) = crate::styles::model_name(name, &display, &mut used);
            self.text_ids.insert(name.clone(), id.clone());
            let mut s = bo_model::Style::new(&id, &shown, bo_model::StyleKind::Character);
            s.custom = crate::styles::is_custom(&shown);
            s.rpr = def.text.clone();
            styles.push((s, def.parent.as_ref()));
        }
        for (s, parent) in &mut styles {
            s.based_on = parent.and_then(|p| self.text_ids.get(p)).cloned();
        }
        self.sheet.styles.extend(styles.into_iter().map(|(s, _)| s));
    }

    /// Run properties of a `text:span` with the text style `name` in text with `around`: a
    /// common style stays a reference, what automatic styles set is direct formatting.
    fn span(&self, name: Option<&str>, around: &RunProps) -> RunProps {
        let mut direct = RunProps::default();
        let mut cur = name;
        for _ in 0..MAX_STYLE_DEPTH {
            let Some(n) = cur else { break };
            if let Some(id) = self.text_ids.get(n) {
                direct.style = Some(id.clone());
                break;
            }
            let Some(def) = self.defs.get(&("text".to_owned(), n.to_owned())) else {
                break;
            };
            direct = direct.inherit(&def.text);
            cur = def.parent.as_deref();
        }
        let plain = RunProps {
            link: None,
            ins: None,
            del: None,
            ..around.clone()
        } == RunProps::default();
        if direct.style.is_some() && !plain {
            // The style goes over the formatting around it, which would be direct here.
            let all = self.resolve("text", name).text;
            direct = RunProps {
                style: direct.style,
                ..all
            };
        }
        direct.inherit(around)
    }

    /// What a paragraph's automatic styles set themselves, and the common style below them
    /// (its model id; `None`: the default style).
    fn direct(&self, name: Option<&str>) -> (ParaProps, RunProps, Option<String>) {
        let (mut para, mut text) = (ParaProps::default(), RunProps::default());
        let mut cur = name;
        for _ in 0..MAX_STYLE_DEPTH {
            let Some(n) = cur else { break };
            if let Some(id) = self.ids.get(n) {
                return (para, text, (n != "Standard").then(|| id.clone()));
            }
            let Some(def) = self.defs.get(&("paragraph".to_owned(), n.to_owned())) else {
                break;
            };
            para = para.inherit(&def.para);
            text = text.inherit(&def.text);
            cur = def.parent.as_deref();
        }
        (para, text, None)
    }

    /// The `style:master-page` named `name` (§16.9).
    fn master<'r>(root: &'r Element, name: &str) -> Option<&'r Element> {
        root.child(OFFICE, "master-styles")?
            .children_named(STYLE, "master-page")
            .find(|m| m.attr(STYLE, "name") == Some(name))
    }

    fn collect_masters(&mut self, root: &Element) {
        if let Some(ms) = root.child(OFFICE, "master-styles") {
            for m in ms.children_named(STYLE, "master-page") {
                if let (Some(name), Some(layout)) =
                    (m.attr(STYLE, "name"), m.attr(STYLE, "page-layout-name"))
                {
                    self.masters.push((name.to_owned(), layout.to_owned()));
                }
            }
        }
    }

    /// Resolved (paragraph props, text props, master page, break-after) of a style.
    fn resolve(&self, family: &str, name: Option<&str>) -> StyleDef {
        let mut chain = Vec::new();
        let mut cur = name.map(str::to_owned);
        while let Some(n) = cur {
            if chain.len() >= MAX_STYLE_DEPTH {
                break;
            }
            let Some(def) = self.defs.get(&(family.to_owned(), n)) else {
                break;
            };
            chain.push(def);
            cur = def.parent.clone();
        }
        let mut out = StyleDef::default();
        // Overlay from the most-derived style down to the root.
        for (i, def) in chain.iter().enumerate() {
            out.para = out.para.inherit(&def.para);
            out.text = out.text.inherit(&def.text);
            if i == 0 {
                out.master_page.clone_from(&def.master_page);
                out.break_after.clone_from(&def.break_after);
                out.page_number = def.page_number;
                out.line_number = def.line_number;
                out.drop_cap.clone_from(&def.drop_cap);
                out.table = def.table.clone();
            }
        }
        out
    }

    fn page(&self, master: &str) -> Option<PageSetup> {
        let layout = self
            .masters
            .iter()
            .find(|(n, _)| n == master)
            .map(|(_, l)| l)?;
        self.page_layouts.get(layout).map(|l| l.0)
    }

    /// Page borders of the master page's layout.
    fn page_borders(&self, master: &str) -> Option<bo_model::PageBorders> {
        let layout = self
            .masters
            .iter()
            .find(|(n, _)| n == master)
            .map(|(_, l)| l)?;
        self.page_layouts.get(layout)?.1.clone()
    }

    fn page_extra(&self, master: &str) -> Option<PageExtra> {
        let (_, layout) = self.masters.iter().find(|(n, _)| n == master)?;
        self.page_layouts.get(layout).map(|l| l.4)
    }

    /// Text columns of the master page's layout.
    fn page_columns(&self, master: &str) -> Option<bo_model::Columns> {
        let layout = self
            .masters
            .iter()
            .find(|(n, _)| n == master)
            .map(|(_, l)| l)?;
        Some(self.page_layouts.get(layout)?.2.clone())
    }

    /// Page number format of the master page's layout.
    fn page_format(&self, master: &str) -> Option<bo_model::PageNumberFormat> {
        let layout = self
            .masters
            .iter()
            .find(|(n, _)| n == master)
            .map(|(_, l)| l)?;
        Some(self.page_layouts.get(layout)?.3)
    }

    fn default_page(&self) -> PageSetup {
        self.page("Standard")
            .or_else(|| self.masters.first().and_then(|(n, _)| self.page(n)))
            .unwrap_or_default()
    }
}

/// `style:paragraph-properties` (ODF 1.3 Part 3, §17.6).
fn para_props(e: &Element) -> ParaProps {
    let len = |ns: &str, n: &str| e.attr(ns, n).and_then(parse_length);
    // §20.216 fo:text-align
    let align = e.attr(FO, "text-align").and_then(|a| match a {
        "start" | "left" => Some(Alignment::Left),
        "end" | "right" => Some(Alignment::Right),
        "center" => Some(Alignment::Center),
        "justify" => Some(Alignment::Justify),
        _ => None,
    });
    // §20.204 fo:line-height, §20.317 style:line-height-at-least
    let line_spacing = if let Some(lh) = e.attr(FO, "line-height") {
        if lh == "normal" {
            Some(LineSpacing::Auto(240))
        } else if let Some(p) = parse_percent(lh) {
            Some(LineSpacing::Auto((p * 2.4).round().clamp(0.0, 1e6) as u32))
        } else {
            parse_length(lh).map(LineSpacing::Exact)
        }
    } else {
        len(STYLE, "line-height-at-least").map(LineSpacing::AtLeast)
    };
    ParaProps {
        align,
        indent_left: len(FO, "margin-left"),
        indent_right: len(FO, "margin-right"),
        indent_first_line: len(FO, "text-indent"),
        space_before: len(FO, "margin-top"),
        space_after: len(FO, "margin-bottom"),
        line_spacing,
        // §20.186 fo:break-before
        page_break_before: e.attr(FO, "break-before").map(|b| b == "page"),
        // §20.175 fo:background-color
        shading: e
            .attr(FO, "background-color")
            .and_then(|c| c.strip_prefix('#'))
            .and_then(Color::from_hex),
        borders: para_borders(e),
        // §17.6: fo:keep-with-next, fo:keep-together
        keep_next: e.attr(FO, "keep-with-next").map(|k| k == "always"),
        keep_lines: e.attr(FO, "keep-together").map(|k| k == "always"),
        // §20.228 fo:widows, §20.214 fo:orphans
        widow_control: e
            .attr(FO, "widows")
            .or_else(|| e.attr(FO, "orphans"))
            .and_then(|n| n.parse::<u32>().ok())
            .map(|n| n >= 2),
        // §20.404 style:writing-mode
        bidi: match e.attr(STYLE, "writing-mode") {
            Some("rl-tb" | "rl") => Some(true),
            Some("lr-tb" | "lr") => Some(false),
            _ => None,
        },
        contextual_spacing: e
            .attr(LOEXT, "contextual-spacing")
            .or_else(|| e.attr(STYLE, "contextual-spacing"))
            .map(|c| c == "true"),
        // §20.335 text:number-lines
        suppress_line_numbers: (e.attr(TEXT, "number-lines") == Some("false")).then_some(true),
        ..ParaProps::default()
    }
}

/// The formatting of a paragraph without text: that of its mark (ECMA-376 Part 1, §17.3.1.29),
/// which gives the line its height.
fn mark_run(p: &mut ParaProps, text: &RunProps) {
    let mut xml = String::new();
    if let Some(f) = &text.font {
        let f = dom::escape(f);
        xml.push_str(&format!(r#"<w:rFonts w:ascii="{f}" w:hAnsi="{f}"/>"#));
    }
    for (tag, on) in [("b", text.bold), ("i", text.italic)] {
        if let Some(on) = on {
            let val = if on { "" } else { r#" w:val="0""# };
            xml.push_str(&format!("<w:{tag}{val}/>"));
        }
    }
    if let Some(s) = text.size {
        xml.push_str(&format!(r#"<w:sz w:val="{}"/>"#, s.0));
    }
    if !xml.is_empty() {
        p.mark_run = Some(Box::new(RunProps {
            font: text.font.clone(),
            bold: text.bold,
            italic: text.italic,
            size: text.size,
            ..RunProps::default()
        }));
        p.unknown
            .push(bo_model::Raw::new(format!("<w:rPr>{xml}</w:rPr>"), 0));
    }
}

/// Paragraph borders (§20.176 fo:border-*) with their distance from the text (§20.218
/// fo:padding-*, whole points).
fn para_borders(e: &Element) -> Option<Borders> {
    let all = e.attr(FO, "border").and_then(border);
    let all_pad = e.attr(FO, "padding").and_then(parse_length);
    let side = |n: &str| {
        let mut b = e
            .attr(FO, &format!("border-{n}"))
            .map_or_else(|| all.clone(), border)?;
        let pad = e
            .attr(FO, &format!("padding-{n}"))
            .and_then(parse_length)
            .or(all_pad)
            .unwrap_or_default();
        b.space = u32::try_from((pad.0 + 10) / 20).unwrap_or(0);
        Some(b)
    };
    let b = Borders {
        top: side("top"),
        bottom: side("bottom"),
        left: side("left"),
        right: side("right"),
        ..Borders::default()
    };
    (b != Borders::default()).then_some(b)
}

/// `style:text-properties` (ODF 1.3 Part 3, §17.10).
fn text_props(e: &Element, fonts: &HashMap<String, String>) -> RunProps {
    // §20.190 fo:font-weight
    let bold = e
        .attr(FO, "font-weight")
        .map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
    // §20.188 fo:font-style
    let italic = e
        .attr(FO, "font-style")
        .map(|s| s == "italic" || s == "oblique");
    // §20.187 fo:font-size (absolute lengths only)
    let size = e
        .attr(FO, "font-size")
        .and_then(parse_length)
        .filter(|t| t.0 > 0)
        .map(|t| HalfPoints(((t.0 + 5) / 10) as u32));
    // §20.282 style:font-name, §20.185 fo:font-family
    let font = e
        .attr(STYLE, "font-name")
        .map(|n| fonts.get(n).cloned().unwrap_or_else(|| n.to_owned()))
        .or_else(|| {
            e.attr(FO, "font-family")
                .map(|f| f.trim_matches(|c| c == '\'' || c == '"').to_owned())
        });
    // §20.389 style:text-underline-style, §20.390 style:text-underline-type
    let underline = e.attr(STYLE, "text-underline-style").map(|s| {
        if s == "none" {
            return Underline::None;
        }
        let double = e.attr(STYLE, "text-underline-type") == Some("double");
        let bold = matches!(
            e.attr(STYLE, "text-underline-width"),
            Some("bold" | "thick")
        );
        let words = e.attr(STYLE, "text-underline-mode") == Some("skip-white-space");
        // The kind with all four, else with the line's style and weight, else a plain line.
        let kinds = crate::odt_write::UNDERLINES;
        let (kind, width) = (
            if double { "double" } else { "single" },
            if bold { "bold" } else { "auto" },
        );
        kinds
            .iter()
            .find(|k| (k.1, k.2, k.3, k.4) == (s, kind, width, words))
            .or_else(|| kinds.iter().find(|k| (k.1, k.2) == (s, kind)))
            .or_else(|| kinds.iter().find(|k| k.1 == s))
            .map_or(Underline::Single, |k| k.0)
    });
    // §20.388 style:text-underline-color
    let underline_color = e
        .attr(STYLE, "text-underline-color")
        .and_then(|c| c.strip_prefix('#'))
        .and_then(Color::from_hex);
    // §20.373 style:text-line-through-style, §20.376 style:text-line-through-type
    let through = e.attr(STYLE, "text-line-through-style");
    let through_type = e.attr(STYLE, "text-line-through-type");
    let double_strike = match (through, through_type) {
        (Some("none") | None, Some("none" | "single")) => Some(false),
        (Some("none") | None, _) => None,
        (_, Some("double")) => Some(true),
        _ => None,
    };
    let strike = through.map(|s| s != "none" && double_strike != Some(true));
    // §20.394 style:text-position without a smaller size: a shift only, in percent of the size.
    let position = e.attr(STYLE, "text-position").and_then(|p| {
        let mut parts = p.split_whitespace();
        let shift = parts.next().and_then(parse_percent)?;
        let full = parts.next().and_then(parse_percent)? >= 100.0;
        let size = size.unwrap_or(HalfPoints(24));
        (full && shift != 0.0).then(|| (shift * f64::from(size.0) / 100.0).round() as i32)
    });
    let relief = e.attr(STYLE, "font-relief");
    // §20.202 fo:language, §20.222 fo:script, §20.188 fo:country and those of the other scripts
    let language = |ns: &str, suffix: &str| {
        let part = |n: &str| {
            e.attr(ns, &format!("{n}{suffix}"))
                .filter(|v| !v.is_empty() && !matches!(*v, "none" | "zxx"))
        };
        let mut tag = part("language")?.to_owned();
        for p in [part("script"), part("country")].into_iter().flatten() {
            tag.push('-');
            tag.push_str(p);
        }
        Some(tag)
    };
    let lang = bo_model::Lang {
        val: language(FO, ""),
        east_asia: language(STYLE, "-asian"),
        bidi: language(STYLE, "-complex"),
    };
    let named = |n: &str| {
        e.attr(STYLE, n)
            .map(|n| fonts.get(n).cloned().unwrap_or_else(|| n.to_owned()))
    };
    // §20.394 style:text-position: "super", "sub" or a shift in percent, then the size
    let vert_align = e.attr(STYLE, "text-position").and_then(|p| {
        let mut parts = p.split_whitespace();
        let shift = parts.next()?;
        let small = parts
            .next()
            .and_then(parse_percent)
            .is_none_or(|s| s < 100.0);
        match (shift, parse_percent(shift)) {
            ("super", _) => Some(VertAlign::Superscript),
            ("sub", _) => Some(VertAlign::Subscript),
            (_, Some(0.0)) => Some(VertAlign::Baseline),
            (_, Some(s)) if small => Some(if s > 0.0 {
                VertAlign::Superscript
            } else {
                VertAlign::Subscript
            }),
            _ => None,
        }
    });
    // §20.175 fo:background-color: a highlight colour (ECMA-376 Part 1, §17.18.40) is a
    // highlight, any other one is shading.
    let background = e
        .attr(FO, "background-color")
        .and_then(|c| c.strip_prefix('#'))
        .and_then(Color::from_hex);
    let highlight = background.filter(|c| Color::from_highlight(c.highlight_name()) == Some(*c));
    // fo:text-transform (only capitals have a counterpart) and §20.189 fo:font-variant
    let caps = e.attr(FO, "text-transform").map(|t| t == "uppercase");
    let small_caps = e.attr(FO, "font-variant").map(|v| v == "small-caps");
    let own = |n: &str| e.attr(crate::ns::BO, n);
    let word = |n: &str| own(n).filter(|v| v.len() <= 64).map(str::to_owned);
    let effects = bo_model::run_fx::TextEffects {
        ligatures: word("ligatures"),
        num_form: word("num-form"),
        num_spacing: word("num-spacing"),
        contextual_alternates: own("contextual-alternates").map(|c| c == "true"),
        stylistic_sets: own("stylistic-sets").map(|s| {
            s.split_whitespace()
                .filter_map(|n| n.parse().ok())
                .filter(|n| (1..=20).contains(n))
                .collect()
        }),
        ..bo_model::run_fx::TextEffects::default()
    };
    // §20.180 fo:color
    let color = e
        .attr(FO, "color")
        .and_then(|c| c.strip_prefix('#'))
        .and_then(Color::from_hex);
    RunProps {
        font,
        size,
        bold,
        italic,
        underline,
        strike,
        caps,
        small_caps,
        color,
        vert_align,
        highlight,
        shading: background.filter(|_| highlight.is_none()),
        // Kept as they are until [`own_scripts`] knows the fonts around them.
        font_east_asia: named("font-name-asian"),
        font_cs: named("font-name-complex"),
        underline_color,
        double_strike,
        position,
        // §20.203 fo:letter-spacing
        spacing: e.attr(FO, "letter-spacing").and_then(|v| match v {
            "normal" => Some(Twips(0)),
            v => parse_length(v),
        }),
        // §20.316 style:letter-kerning: ECMA-376 Part 1, §17.3.2.19 kern from 1 pt on
        kern: e
            .attr(STYLE, "letter-kerning")
            .map(|k| HalfPoints(if k == "true" { 2 } else { 0 })),
        // §20.387 style:text-scale (ECMA-376 Part 1, §17.18.95: 1 to 600)
        scale: e
            .attr(STYLE, "text-scale")
            .and_then(parse_percent)
            .map(|p| p.round().clamp(1.0, 600.0) as u32),
        no_proof: own("no-proof").map(|n| n == "true"),
        effects: (effects != bo_model::run_fx::TextEffects::default()).then(|| Box::new(effects)),
        // §20.427 text:display
        hidden: e.attr(TEXT, "display").map(|d| d == "none"),
        // §20.378 style:text-outline
        outline: e.attr(STYLE, "text-outline").map(|o| o == "true"),
        // §20.226 fo:text-shadow
        shadow: e.attr(FO, "text-shadow").map(|s| s != "none"),
        // §20.283 style:font-relief
        emboss: relief.map(|r| r == "embossed"),
        imprint: relief.map(|r| r == "engraved"),
        lang: (!lang.is_empty()).then_some(lang),
        ..RunProps::default()
    }
}

/// `style:page-layout-properties` (ODF 1.3 Part 3, §17.2).
fn page_props(e: &Element) -> PageSetup {
    let d = PageSetup::default();
    let len = |n: &str, def| e.attr(FO, n).and_then(parse_length).unwrap_or(def);
    PageSetup {
        width: len("page-width", d.width),
        height: len("page-height", d.height),
        margin_top: len("margin-top", d.margin_top),
        margin_bottom: len("margin-bottom", d.margin_bottom),
        margin_left: len("margin-left", d.margin_left),
        margin_right: len("margin-right", d.margin_right),
        ..d
    }
}

/// §20.314 style:num-format of a page layout's page numbers.
fn page_number_format(e: &Element) -> bo_model::PageNumberFormat {
    match e.attr(STYLE, "num-format") {
        Some("a") => bo_model::PageNumberFormat::LowerLetter,
        Some("A") => bo_model::PageNumberFormat::UpperLetter,
        Some("i") => bo_model::PageNumberFormat::LowerRoman,
        Some("I") => bo_model::PageNumberFormat::UpperRoman,
        _ => bo_model::PageNumberFormat::Decimal,
    }
}

/// A `style:page-layout` (§16.5). A header (footer) area (§16.6 style:header-style) sits
/// inside the page margin: the header distance is the page margin and the body starts below
/// the area (its height plus its spacing), as in a word processing page.
/// A page layout: page, borders, text columns, page number format.
type PageLayout = (
    PageSetup,
    Option<bo_model::PageBorders>,
    bo_model::Columns,
    bo_model::PageNumberFormat,
    PageExtra,
);

/// What a page layout says beside its size and margins.
#[derive(Debug, Clone, Copy, Default)]
struct PageExtra {
    /// The part of the margin that is a gutter (ECMA-376 Part 1, §17.6.11 pgMar).
    gutter: Twips,
    gutter_at_top: bool,
    /// §19.509 style:page-usage="mirrored".
    mirrored: bool,
    /// §20.175 fo:background-color.
    background: Option<Color>,
    /// §20.404.3 style:writing-mode.
    direction: Option<bo_model::TextDirection>,
}

fn page_layout(e: &Element) -> PageLayout {
    let props = e.child(STYLE, "page-layout-properties");
    let mut page = props.map_or_else(PageSetup::default, page_props);
    let own = |n: &str| props.and_then(|p| p.attr(crate::ns::BO, n));
    let extra = PageExtra {
        gutter: own("gutter").and_then(parse_length).unwrap_or_default(),
        gutter_at_top: own("gutter-side") == Some("top"),
        mirrored: e.attr(STYLE, "page-usage") == Some("mirrored"),
        background: props
            .and_then(|p| p.attr(FO, "background-color"))
            .and_then(|c| c.strip_prefix('#'))
            .and_then(Color::from_hex),
        direction: props.and_then(cell_direction),
    };
    if extra.gutter_at_top {
        page.margin_top.0 -= extra.gutter.0;
    } else {
        page.margin_left.0 -= extra.gutter.0;
    }
    // Page borders (§20.176, §20.218): the text starts inside the border and its padding.
    let mut borders = None;
    if let Some(b) = props.and_then(para_borders) {
        let pad = |side: &str| {
            props
                .and_then(|p| {
                    p.attr(FO, &format!("padding-{side}"))
                        .or(p.attr(FO, "padding"))
                })
                .and_then(parse_length)
                .unwrap_or_default()
        };
        let from_page = own("border-offset") == Some("page");
        let edge = |x: Option<Border>, side: &str, margin: &mut Twips| {
            let mut x = x?;
            let pad = pad(side);
            if from_page {
                x.space = u32::try_from(margin.0 / 20).unwrap_or(0);
            }
            if let Some(style) = own(&format!("border-{side}-style")) {
                if style.len() <= 64 && style.chars().all(|c| c.is_ascii_alphanumeric()) {
                    style.clone_into(&mut x.style);
                }
            }
            margin.0 += pad.0 + i32::try_from(x.size * 5 / 2).unwrap_or(0);
            Some(bo_model::PageBorder {
                line: x,
                shadow: false,
                frame: false,
            })
        };
        borders = Some(bo_model::PageBorders {
            top: edge(b.top, "top", &mut page.margin_top),
            bottom: edge(b.bottom, "bottom", &mut page.margin_bottom),
            left: edge(b.left, "left", &mut page.margin_left),
            right: edge(b.right, "right", &mut page.margin_right),
            offset_from_page: from_page,
            display: own("border-display")
                .map(bo_model::PageBorderDisplay::parse)
                .unwrap_or_default(),
            behind: own("border-behind") == Some("true"),
        });
    }
    let area = |tag: &str| {
        let p = e
            .child(STYLE, tag)?
            .child(STYLE, "header-footer-properties")?;
        let len = |n: &str| p.attr(FO, n).and_then(parse_length).unwrap_or_default().0;
        let height = p
            .attr(FO, "min-height")
            .or_else(|| p.attr(SVG, "height"))
            .and_then(parse_length)
            .unwrap_or_default()
            .0;
        Some(height + len("margin-bottom") + len("margin-top"))
    };
    if let Some(room) = area("header-style") {
        page.header = page.margin_top;
        page.margin_top = Twips(page.margin_top.0 + room);
    }
    if let Some(room) = area("footer-style") {
        page.footer = page.margin_bottom;
        page.margin_bottom = Twips(page.margin_bottom.0 + room);
    }
    let side_gutter = if extra.gutter_at_top {
        0
    } else {
        extra.gutter.0
    };
    let columns = props
        .and_then(|p| p.child(STYLE, "columns"))
        .map(|c| {
            page_columns(
                c,
                page.width.0 - page.margin_left.0 - page.margin_right.0 - side_gutter,
            )
        })
        .unwrap_or_default();
    let format = props.map_or_else(Default::default, page_number_format);
    (page, borders, columns, format, extra)
}

/// `style:columns` (ODF 1.3 Part 3, §17.12): the count and gap (§20.188, §20.189), a
/// separator line (§17.13 `style:column-sep`) and columns of their own width (§17.14
/// `style:column`: `style:rel-width` share of `text_width`, its start and end indents
/// halves of the gaps).
fn page_columns(e: &Element, text_width: i32) -> bo_model::Columns {
    RawColumns::parse(e).resolve(text_width)
}

/// A `style:columns` as written: count, gap, separator and each column's
/// (`style:rel-width`, start indent, end indent).
#[derive(Debug, Clone, Default)]
struct RawColumns {
    count: u16,
    gap: Option<Twips>,
    separator: bool,
    cols: Vec<(i64, i32, i32)>,
}

impl RawColumns {
    fn parse(e: &Element) -> RawColumns {
        RawColumns {
            count: e
                .attr(FO, "column-count")
                .and_then(|n| n.parse::<u16>().ok())
                .unwrap_or(1)
                .clamp(1, 45),
            gap: e.attr(FO, "column-gap").and_then(parse_length),
            separator: e
                .child(STYLE, "column-sep")
                .is_some_and(|s| s.attr(STYLE, "style") != Some("none")),
            cols: e
                .children_named(STYLE, "column")
                .take(45)
                .map(|col| {
                    let rel = col
                        .attr(STYLE, "rel-width")
                        .and_then(|w| w.trim_end_matches('*').parse::<i64>().ok())
                        .unwrap_or(0)
                        .clamp(0, 1 << 40);
                    let len =
                        |n: &str| col.attr(FO, n).and_then(parse_length).unwrap_or_default().0;
                    (rel, len("start-indent"), len("end-indent"))
                })
                .collect(),
        }
    }

    /// The columns on a text area `text_width` wide (`style:rel-width` shares of it).
    fn resolve(&self, text_width: i32) -> bo_model::Columns {
        let mut c = bo_model::Columns {
            count: self.count,
            separator: self.separator,
            ..bo_model::Columns::default()
        };
        if let Some(gap) = self.gap {
            c.space = Twips(gap.0.clamp(0, 31_680));
        }
        let cols = &self.cols;
        let total: i64 = cols.iter().map(|c| c.0).sum();
        if cols.len() > 1 && total > 0 && text_width > 0 {
            let scale = |rel: i64| i32::try_from(rel * i64::from(text_width) / total).unwrap_or(0);
            c.count = u16::try_from(cols.len()).unwrap_or(1);
            c.cols = cols
                .iter()
                .enumerate()
                .map(|(i, (rel, start, end))| {
                    let next_start = cols.get(i + 1).map_or(0, |n| n.1);
                    bo_model::ColumnDef {
                        width: Twips((scale(*rel) - start - end).max(0)),
                        space: Twips(if i + 1 < cols.len() {
                            end + next_start
                        } else {
                            0
                        }),
                    }
                })
                .collect();
            // Columns of one width are equal columns.
            let first = c.cols[0];
            if c.cols[..c.cols.len() - 1]
                .iter()
                .all(|d| (d.width.0 - first.width.0).abs() <= 1 && d.space == first.space)
                && (c.cols[c.cols.len() - 1].width.0 - first.width.0).abs() <= 1
            {
                c.space = first.space;
                c.cols.clear();
            }
        }
        c
    }
}

/// The DrawingML preset of a shape element (§10.6.1 draw:custom-shape by its
/// `draw:enhanced-geometry/@draw:type`, §10.3.2 draw:rect, §10.3.4 draw:ellipse).
fn shape_preset(e: &Element) -> Option<&str> {
    if e.ns != crate::ns::DRAW {
        return None;
    }
    Some(match e.name.as_str() {
        "rect" => "rect",
        "ellipse" => "ellipse",
        "custom-shape" => e
            .child(crate::ns::DRAW, "enhanced-geometry")
            .and_then(|g| g.attr(crate::ns::DRAW, "type"))
            .and_then(crate::outline::preset_of)
            .unwrap_or("rect"),
        _ => return None,
    })
}

/// Builds runs for one paragraph, merging adjacent runs with equal props.
struct RunBuilder {
    runs: Vec<Run>,
    /// Whether the previous emitted character was white space (§6.1.2 collapsing).
    last_space: bool,
    /// Inside a tracked insertion (§5.5.8 `text:change-start` … `text:change-end`).
    ins: Option<bo_model::RevMark>,
    /// Inside a tracked change of formatting.
    format: Option<OpenFormat>,
    /// Id of the change of the paragraph's own formatting.
    para_change: Option<String>,
    /// Formatting of the paragraph's text.
    base: RunProps,
    /// The last run is one of its own ([`RunBuilder::push_apart`]).
    apart: bool,
}

/// A change of formatting (§5.5.5) that has begun.
#[derive(Clone)]
struct OpenFormat {
    id: String,
    info: bo_model::RevisionInfo,
    /// The formatting before; `None`: not said.
    old: Option<RunProps>,
}

impl RunBuilder {
    /// `props` with the tracked changes that are open.
    fn marked(&self, props: &RunProps) -> RunProps {
        let mut out = props.clone();
        if props.del.is_none() {
            if self.ins.is_some() {
                out.ins.clone_from(&self.ins);
            }
            out.change = self.format.as_ref().map(|f| {
                Box::new(bo_model::RunPropsChange {
                    info: f.info.clone(),
                    old: f.old.clone().unwrap_or_else(|| RunProps {
                        link: None,
                        ..props.clone()
                    }),
                })
            });
        }
        out
    }

    fn push(&mut self, props: &RunProps, item: RunContent) {
        let marked;
        let props = if self.ins.is_some() || self.format.is_some() {
            marked = self.marked(props);
            &marked
        } else {
            props
        };
        if std::mem::take(&mut self.apart) {
            self.runs.push(Run {
                props: props.clone(),
                content: vec![item],
            });
            return;
        }
        if let (Some(last), RunContent::Text(t)) = (self.runs.last_mut(), &item) {
            if last.props == *props {
                if let Some(RunContent::Text(prev)) = last.content.last_mut() {
                    prev.push_str(t);
                    return;
                }
            }
        }
        match self.runs.last_mut() {
            Some(last) if last.props == *props => last.content.push(item),
            _ => self.runs.push(Run {
                props: props.clone(),
                content: vec![item],
            }),
        }
    }

    /// `item` in a run of its own.
    fn push_apart(&mut self, props: &RunProps, item: RunContent) {
        self.runs.push(Run {
            props: self.marked(props),
            content: vec![item],
        });
        self.apart = true;
    }

    /// Text node: white-space sequences collapse to one space (ODF 1.3 Part 3, §6.1.2).
    fn text(&mut self, props: &RunProps, s: &str) {
        let mut out = String::new();
        for c in s.chars() {
            // The characters of ECMA-376 Part 1, §17.3.3.18 noBreakHyphen and §17.3.3.29
            // softHyphen.
            let hyphen = match c {
                '\u{2011}' => Some(RunContent::NoBreakHyphen),
                '\u{AD}' => Some(RunContent::SoftHyphen),
                _ => None,
            };
            if let Some(h) = hyphen {
                if !out.is_empty() {
                    self.push(props, RunContent::Text(std::mem::take(&mut out)));
                }
                self.push(props, h);
                self.last_space = false;
            } else if matches!(c, ' ' | '\t' | '\n' | '\r') {
                if !self.last_space {
                    out.push(' ');
                    self.last_space = true;
                }
            } else {
                out.push(c);
                self.last_space = false;
            }
        }
        if !out.is_empty() {
            self.push(props, RunContent::Text(out));
        }
    }

    /// `text:s` spaces are never collapsed, nor do they collapse what follows.
    fn literal(&mut self, props: &RunProps, s: &str) {
        self.last_space = false;
        self.push(props, RunContent::Text(s.to_owned()));
    }

    fn finish(mut self) -> Vec<Run> {
        // Trailing collapsed white space is insignificant.
        if let Some(last) = self.runs.last_mut() {
            if let Some(RunContent::Text(t)) = last.content.last_mut() {
                if self.last_space && t.ends_with(' ') {
                    t.pop();
                }
                if t.is_empty() {
                    last.content.pop();
                }
            }
            if last.content.is_empty() {
                self.runs.pop();
            }
        }
        self.runs
    }
}

/// §10.3.18 svg:desc of a frame or shape, else its §10.3.17 svg:title.
fn description(e: &Element) -> String {
    e.child(SVG, "desc")
        .or_else(|| e.child(SVG, "title"))
        .map(flat_text)
        .unwrap_or_default()
}

/// Pictures read from the package.
#[derive(Default)]
struct Media {
    /// Media part name → bytes ([`Document::media`]).
    parts: BTreeMap<String, Arc<Vec<u8>>>,
    /// Package path → media part name (a picture used twice is stored once).
    by_path: HashMap<String, String>,
    /// The charts that pictures stand for, by media part name (`None`: not asked for).
    charts: Option<BTreeMap<String, crate::OdpChart>>,
}

struct Reader<'a> {
    styles: &'a Styles,
    pkg: &'a OdfPackage,
    media: RefCell<Media>,
    sections: Vec<Section>,
    /// Blocks of the table cells being read (innermost last); empty in the body.
    cells: Vec<Vec<Block>>,
    /// Open lists, outermost first: (list style, the current item's label is still unused,
    /// numbering instance of an outermost list).
    lists: Vec<(Option<String>, bool, Option<i32>)>,
    /// `xml:id` → numbering instance of the lists read.
    lists_by_id: HashMap<String, i32>,
    /// List style → numbering instance of the last list with it.
    lists_by_style: HashMap<String, i32>,
    /// List style → numbering instance id.
    list_ids: HashMap<String, i32>,
    numbering: Numbering,
    footnotes: BTreeMap<i32, Vec<Block>>,
    endnotes: BTreeMap<i32, Vec<Block>>,
    /// A note body is being read (notes do not nest).
    in_note: bool,
    /// A shape's text is being read (shapes in shapes are not read).
    in_shape: bool,
    /// Master page of each section (`None`: the default one).
    section_masters: Vec<Option<String>>,
    /// Comments read from `office:annotation`s.
    comments: Vec<bo_model::Comment>,
    /// Annotation names whose `office:annotation-end` is still to come → comment id.
    open_comments: HashMap<String, i32>,
    /// A change of formatting that goes on in the next paragraph.
    format: Option<OpenFormat>,
    /// What is left of [`MAX_SPACES`] and [`MAX_REPEATED`].
    spaces: usize,
    repeats: usize,
    /// Id of the last revision without a region.
    revisions: i32,
    /// `text:changed-region`s by id (§5.5.2).
    changes: HashMap<String, Change>,
    /// Name of each comment and of the one it answers (empty: none).
    threads: Vec<(String, String)>,
    /// An insertion is open across paragraphs.
    ins: Option<bo_model::RevMark>,
    /// Bookmark name → (`w:id`, its end is still to come).
    bookmark_ids: HashMap<String, (usize, bool)>,
    /// Sections read from a `text:section` (their columns are their own).
    inline: Vec<bool>,
    /// The body continues after a `text:section`: its next block starts a section.
    after_inline: bool,
    /// Where the entries of the open table of contents begin ([`Self::end_of_text`]).
    toc_from: Option<(usize, usize)>,
    /// The line number each section's first paragraph restarts at (§20.334).
    line_restarts: Vec<Option<u32>>,
    /// Open field marks, outermost first.
    fields: Vec<OpenField>,
    /// The number of the paragraph being read, and how many were read.
    paragraphs: usize,
    count: usize,
}

/// A field whose `field:fieldmark-end` is still to come.
enum OpenField {
    /// Until its separator: the paragraph ([`Reader::paragraphs`]) and the run its result
    /// begins at.
    Code(Option<(usize, usize)>),
    Form,
    Unknown,
}

/// The separator of a field (ECMA-376 Part 1, §17.16.18) as a run.
fn separator(props: &RunProps) -> Run {
    Run {
        props: props.clone(),
        content: vec![fields::fld("separate")],
    }
}

/// A tracked change of `text:tracked-changes` (ODF 1.3 Part 3, §5.5).
struct Change {
    /// Who and when (§5.5.6 `office:change-info`).
    mark: bo_model::RevMark,
    /// The deleted paragraphs (`None`: an insertion or a format change); taken where they are
    /// shown, so that regions naming each other end.
    deleted: Option<Vec<Element>>,
    /// The deleted text had been inserted.
    inserted: Option<bo_model::RevMark>,
    /// A format change (§5.5.5).
    format: bool,
    /// The text style before a format change ("" for none; `None`: not said).
    old_style: Option<String>,
    /// The paragraph style before a change of a paragraph's formatting, and the level it had
    /// in its list.
    old_para: Option<(String, Option<u8>)>,
}

/// Revision ids of the changes that have no region begin after this.
const FIRST_OWN_ID: i32 = 1_000_000;

/// The changes of `text:tracked-changes` (at most 100 000).
fn read_changes(text: &Element) -> HashMap<String, Change> {
    let mut out = HashMap::new();
    let mut own_ids = FIRST_OWN_ID / 2;
    for (k, region) in text
        .children_named(TEXT, "tracked-changes")
        .flat_map(|t| t.children_named(TEXT, "changed-region"))
        .take(100_000)
        .enumerate()
    {
        let Some(id) = region
            .attr(TEXT, "id")
            .or_else(|| region.attr("http://www.w3.org/XML/1998/namespace", "id"))
        else {
            continue;
        };
        let Some((kind, el)) = ["insertion", "deletion", "format-change"]
            .iter()
            .find_map(|k| region.child(TEXT, k).map(|e| (*k, e)))
        else {
            continue;
        };
        let info = el.child(OFFICE, "change-info");
        let text_of = |e: &Element| {
            e.children
                .iter()
                .filter_map(|n| match n {
                    Node::Text(t) => Some(t.as_str()),
                    Node::Element(_) => None,
                })
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let author = info
            .and_then(|i| i.child(crate::ns::DC, "creator"))
            .map(text_of)
            .unwrap_or_default();
        let date = info
            .and_then(|i| i.child(crate::ns::DC, "date"))
            .map(text_of)
            .filter(|d| !d.is_empty() && d != crate::odt_write::NO_CHANGE_DATE);
        let deleted = (kind == "deletion").then(|| {
            el.children_named(TEXT, "p")
                .chain(el.children_named(TEXT, "h"))
                .take(10_000)
                .cloned()
                .collect()
        });
        out.insert(
            id.to_owned(),
            Change {
                mark: bo_model::RevMark {
                    info: bo_model::RevisionInfo {
                        id: i32::try_from(k + 1).unwrap_or(i32::MAX),
                        author,
                        date,
                    },
                    moved: el.attr(crate::ns::BO, "moved") == Some("true"),
                },
                inserted: crate::odt_revision::read_mark(el, "inserted", &mut own_ids),
                deleted,
                format: kind == "format-change",
                old_style: el.attr(crate::ns::BO, "style-name").map(str::to_owned),
                old_para: el.attr(crate::ns::BO, "paragraph-style-name").map(|n| {
                    let level = el
                        .attr(crate::ns::BO, "list-level")
                        .and_then(|l| l.parse::<u8>().ok())
                        .and_then(|l| l.checked_sub(1))
                        .filter(|l| *l < 9);
                    (n.to_owned(), level)
                }),
            },
        );
    }
    out
}

/// The field instruction of an ODF field (ODF 1.3 Part 3, §7); `None` for a fixed date or
/// time, a page number of another page, or a reference without a name.
fn field_instr(e: &Element) -> Option<String> {
    let fixed = e.attr(TEXT, "fixed") == Some("true");
    Some(match e.name.as_str() {
        "page-number" => {
            if e.attr(TEXT, "select-page").is_some_and(|s| s != "current")
                || e.attr(TEXT, "page-adjust").is_some_and(|a| a != "0")
            {
                return None;
            }
            "PAGE".into()
        }
        "page-count" => "NUMPAGES".into(),
        "word-count" => "NUMWORDS".into(),
        "character-count" => "NUMCHARS".into(),
        "initial-creator" => "AUTHOR".into(),
        "creator" => "LASTSAVEDBY".into(),
        "title" => "TITLE".into(),
        "subject" => "SUBJECT".into(),
        "keywords" => "KEYWORDS".into(),
        "date" if !fixed => "DATE".into(),
        "time" if !fixed => "TIME".into(),
        "file-name" => match e.attr(TEXT, "display") {
            Some("full" | "path") => "FILENAME \\p".into(),
            _ => "FILENAME".into(),
        },
        "bookmark-ref" => {
            let name = e
                .attr(TEXT, "ref-name")
                .filter(|n| !n.is_empty() && !n.chars().any(|c| c.is_whitespace() || c == '"'))?;
            match e.attr(TEXT, "reference-format") {
                Some("page") => format!("PAGEREF {name} \\h"),
                Some("text") | None => format!("REF {name} \\h"),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// Text of an element and its descendants (`text:s` as spaces, `text:tab` as a tab).
fn flat_text(e: &Element) -> String {
    let mut out = String::new();
    for n in &e.children {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(c) if c.is(TEXT, "s") => {
                let n: usize = c
                    .attr(TEXT, "c")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1)
                    .min(10_000);
                out.push_str(&" ".repeat(n.max(1)));
            }
            Node::Element(c) if c.is(TEXT, "tab") => out.push('\t'),
            Node::Element(c) => out.push_str(&flat_text(c)),
        }
        if out.len() > 1_000_000 {
            break;
        }
    }
    out
}

/// Most spaces a document takes from `text:s` elements that stand for many (§6.1.3).
const MAX_SPACES: usize = 1_000_000;
/// Most blocks, runs and cells of a document made by repeating table cells and rows.
const MAX_REPEATED: usize = 100_000;
/// Bytes of text that count as one more run.
const TEXT_UNIT: usize = 64;

/// The size of `blocks` in blocks, runs and cells.
fn weight(blocks: &[Block]) -> usize {
    let size = |c: &RunContent| match c {
        RunContent::Text(t) => 1 + t.len() / TEXT_UNIT,
        _ => 1,
    };
    let run = |r: &bo_model::Run| r.content.iter().map(size).sum::<usize>();
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => 1 + p.runs.iter().map(run).sum::<usize>(),
            Block::Table(t) => {
                let cells = t.rows.iter().flat_map(|r| &r.cells);
                1 + cells.map(|c| 1 + weight(&c.blocks)).sum::<usize>()
            }
            Block::Opaque(_) => 1,
        })
        .sum()
}

/// Most columns or rows taken from a table (repeat counts are capped to this).
const MAX_TABLE_CELLS: usize = 1024;

impl Reader<'_> {
    fn inline(&mut self, el: &Element, props: &RunProps, b: &mut RunBuilder, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for n in &el.children {
            match n {
                Node::Text(t) => b.text(props, t),
                Node::Element(e) => {
                    if e.ns == TEXT {
                        match e.name.as_str() {
                            // §6.1.3 text:s
                            "s" => {
                                let c: usize = e
                                    .attr(TEXT, "c")
                                    .and_then(|c| c.parse().ok())
                                    .unwrap_or(1)
                                    .min(10_000)
                                    .min(self.spaces);
                                self.spaces -= c;
                                b.literal(props, &" ".repeat(c.max(1)));
                            }
                            // §6.1.4 text:tab, §6.1.5 text:line-break
                            "tab" => {
                                b.last_space = false;
                                b.push(props, RunContent::Tab);
                            }
                            "line-break" => {
                                b.last_space = true;
                                b.push(props, RunContent::LineBreak);
                            }
                            // §6.1.7 text:span
                            "span" => {
                                let p = self.styles.span(e.attr(TEXT, "style-name"), props);
                                self.inline(e, &p, b, depth + 1);
                            }
                            // §6.3 text:note
                            "note" => self.note(e, props, b, depth + 1),
                            // §6.2.1: a bookmark (a point is a start and an end).
                            "bookmark" | "bookmark-start" | "bookmark-end" => {
                                self.bookmark(e, props, b);
                            }
                            // Reference and index marks: no body text.
                            "reference-mark"
                            | "reference-mark-start"
                            | "reference-mark-end"
                            | "soft-page-break"
                            | "toc-mark"
                            | "alphabetical-index-mark" => {}
                            // §5.5.8 / §5.5.9: an insertion between its start and end marks.
                            "change-start" => {
                                let id = e.attr(TEXT, "change-id").unwrap_or_default();
                                match self.changes.get(id) {
                                    Some(c) if c.old_para.is_some() => {
                                        b.para_change = Some(id.to_owned());
                                    }
                                    Some(c) if c.format => {
                                        b.format = Some(OpenFormat {
                                            id: id.to_owned(),
                                            info: c.mark.info.clone(),
                                            old: c.old_style.as_deref().map(|n| {
                                                let n = Some(n).filter(|n| !n.is_empty());
                                                self.styles.span(n, &b.base)
                                            }),
                                        });
                                    }
                                    Some(c) if c.deleted.is_none() => {
                                        b.ins = Some(c.mark.clone());
                                    }
                                    _ => {}
                                }
                            }
                            "change-end" => {
                                let id = e.attr(TEXT, "change-id").unwrap_or_default();
                                if b.format.as_ref().is_some_and(|f| f.id == id) {
                                    b.format = None;
                                } else if self.changes.get(id).is_none_or(|c| !c.format) {
                                    b.ins = None;
                                }
                            }
                            // §5.5.7 text:change: the deleted text where it was.
                            "change" => {
                                let id = e.attr(TEXT, "change-id").unwrap_or_default();
                                self.deleted(id, props, b, depth + 1);
                            }
                            // §6.1.8 text:a
                            "a" => {
                                let mut p = props.clone();
                                p.link = e
                                    .attr(crate::ns::XLINK, "href")
                                    .filter(|h| !h.is_empty())
                                    .map(|h| crate::package::link_from_document(h).to_owned());
                                self.inline(e, &p, b, depth + 1);
                            }
                            // §6.4 text:ruby
                            "ruby" => {
                                if let Some(xml) = self.ruby(e, props) {
                                    b.last_space = false;
                                    b.push(props, RunContent::Opaque(bo_model::Raw::new(xml, 0)));
                                }
                            }
                            "sequence" if fields::sequence_instr(e).is_some() => {
                                // §7.4.13 text:sequence
                                b.last_space = false;
                                b.push(
                                    props,
                                    RunContent::Field {
                                        instr: fields::sequence_instr(e).unwrap_or_default(),
                                        cached: flat_text(e),
                                        locked: false,
                                        codes: false,
                                    },
                                );
                            }
                            // §7 fields with a field instruction of their own.
                            "page-number" | "page-count" | "word-count" | "character-count"
                            | "initial-creator" | "creator" | "title" | "subject" | "keywords"
                            | "date" | "time" | "file-name" | "bookmark-ref"
                                if field_instr(e).is_some() =>
                            {
                                let instr = field_instr(e).unwrap_or_default();
                                let cached = e
                                    .children
                                    .iter()
                                    .filter_map(|n| match n {
                                        Node::Text(t) => Some(t.as_str()),
                                        Node::Element(_) => None,
                                    })
                                    .collect::<String>();
                                b.last_space = false;
                                b.push(
                                    props,
                                    RunContent::Field {
                                        instr,
                                        cached,
                                        locked: false,
                                        codes: false,
                                    },
                                );
                            }
                            // Other fields (text:date, ...) show their content.
                            _ => self.inline(e, props, b, depth + 1),
                        }
                    } else if e.ns == crate::ns::FIELD {
                        self.field_mark(e, props, b);
                    } else if e.is(LOEXT, "content-control") {
                        b.last_space = false;
                        let control = Box::new(fields::control(e));
                        let block = control.block;
                        b.push_apart(props, RunContent::ControlStart(control));
                        self.inline(e, props, b, depth + 1);
                        b.last_space = false;
                        b.push_apart(props, RunContent::ControlEnd(block));
                    } else if e.is(OFFICE, "annotation") {
                        // §14.1: a comment on the text up to its office:annotation-end, or at
                        // this point when it has no name.
                        if let Some(id) = self.annotation(e, depth) {
                            b.last_space = false;
                            match e.attr(OFFICE, "name").filter(|n| !n.is_empty()) {
                                Some(n) => {
                                    self.open_comments.insert(n.to_owned(), id);
                                    b.push(props, RunContent::CommentStart(id));
                                }
                                None => b.push(props, RunContent::CommentRef(id)),
                            }
                        }
                    } else if e.is(OFFICE, "annotation-end") {
                        // §14.2
                        if let Some(id) = e
                            .attr(OFFICE, "name")
                            .and_then(|n| self.open_comments.remove(n))
                        {
                            b.push(props, RunContent::CommentEnd(id));
                            b.push(props, RunContent::CommentRef(id));
                        }
                    } else if e.is(crate::ns::DRAW, "frame") {
                        // Equations, pictures and text boxes; of other objects the picture
                        // that stands for them.
                        if let Some(xml) = self.equation(e) {
                            b.last_space = false;
                            // As in a .docx: an Office Math zone stands beside the runs.
                            b.push(props, RunContent::Markup(bo_model::Raw::new(xml, 0)));
                            continue;
                        }
                        let img = if let Some(tb) = e.child(crate::ns::DRAW, "text-box") {
                            self.shape(e, "rect", Some(tb), depth)
                        } else {
                            self.chart(e).or_else(|| self.picture(e))
                        };
                        if let Some(img) = img {
                            b.last_space = false;
                            b.push(props, RunContent::Image(Box::new(img)));
                        }
                    } else if e.is(crate::ns::DRAW, "g") {
                        if let Some(img) = self.group(e, depth) {
                            b.last_space = false;
                            b.push(props, RunContent::Image(Box::new(img)));
                        }
                    } else if let Some(preset) = shape_preset(e) {
                        if let Some(img) = self.shape(e, preset, Some(e), depth) {
                            b.last_space = false;
                            b.push(props, RunContent::Image(Box::new(img)));
                        }
                    } else if e.ns == crate::ns::DRAW {
                    } else {
                        self.inline(e, props, b, depth + 1);
                    }
                }
            }
        }
    }

    /// The content of the deletion `id` (§5.5.4 text:deletion), as deleted runs.
    fn deleted(&mut self, id: &str, props: &RunProps, b: &mut RunBuilder, depth: usize) {
        let Some(c) = self.changes.get_mut(id) else {
            return;
        };
        let paragraphs = c.deleted.as_mut().map(std::mem::take).unwrap_or_default();
        let (mark, ins) = (c.mark.clone(), c.inserted.clone());
        // Fields begin and end on the same side.
        let fields = std::mem::take(&mut self.fields);
        let mut runs: Vec<Run> = Vec::new();
        for (i, p) in paragraphs.iter().enumerate() {
            let mut inner = RunBuilder {
                runs: Vec::new(),
                last_space: true,
                ins: None,
                format: None,
                para_change: None,
                base: b.base.clone(),
                apart: false,
            };
            self.inline(p, props, &mut inner, depth);
            if i > 0 {
                runs.push(Run::text(" ", props.clone()));
            }
            runs.extend(inner.finish());
        }
        self.fields = fields;
        if runs.is_empty() {
            return;
        }
        b.last_space = false;
        b.apart = true;
        b.runs.extend(runs.into_iter().map(|mut r| {
            if r.props.del.is_none() {
                r.props.del = Some(mark.clone());
                r.props.ins.clone_from(&ins);
            }
            r
        }));
    }

    /// A mark of a field ODF has no element for ([`crate::odt_fields`]).
    fn field_mark(&mut self, e: &Element, props: &RunProps, b: &mut RunBuilder) {
        b.last_space = false;
        match e.name.as_str() {
            "fieldmark-start" | "fieldmark" => {
                let point = e.name == "fieldmark";
                let mark = match fields::field_mark(e) {
                    Some(fields::FieldMark::Code(code)) => {
                        for c in fields::begin(&code) {
                            b.push_apart(props, c);
                        }
                        if point {
                            b.push_apart(props, fields::fld("end"));
                        }
                        OpenField::Code(Some((self.paragraphs, b.runs.len())))
                    }
                    Some(fields::FieldMark::Form(f)) => {
                        b.push_apart(props, RunContent::FormField(f));
                        if point {
                            b.push_apart(props, RunContent::FormEnd);
                        }
                        OpenField::Form
                    }
                    None => OpenField::Unknown,
                };
                if !point {
                    self.fields.push(mark);
                }
            }
            "fieldmark-separator" => {
                if let Some(OpenField::Code(at @ Some(_))) = self.fields.last_mut() {
                    *at = None;
                    b.push_apart(props, fields::fld("separate"));
                }
            }
            "fieldmark-end" => match self.fields.pop() {
                Some(OpenField::Code(at)) => {
                    // A result without a separator before it.
                    if let Some((p, at)) = at {
                        if p == self.paragraphs && at < b.runs.len() {
                            b.runs.insert(at, separator(props));
                        }
                    }
                    b.push_apart(props, fields::fld("end"));
                }
                Some(OpenField::Form) => b.push_apart(props, RunContent::FormEnd),
                Some(OpenField::Unknown) | None => {}
            },
            _ => {}
        }
    }

    /// A group of shapes (ODF 1.3 Part 3, §10.3.15 draw:g) as a picture whose media is the
    /// group's shape tree ([`bo_model::diagram::group_name`]): its frame is the box around the
    /// shapes, anchored where they are. Nested groups are flattened; `None` without a shape.
    fn group(&mut self, g: &Element, depth: usize) -> Option<Image> {
        fn collect<'e>(g: &'e Element, depth: usize, out: &mut Vec<&'e Element>) {
            if depth > dom::MAX_DEPTH {
                return;
            }
            for c in g.elements() {
                if c.is(crate::ns::DRAW, "g") {
                    collect(c, depth + 1, out);
                } else {
                    out.push(c);
                }
            }
        }
        let mut kids = Vec::new();
        collect(g, depth, &mut kids);
        let emu = |t: Twips| i64::from(t.0) * 635;
        let mut members = Vec::new();
        for c in kids {
            let (preset, text) = if let Some(tb) = c
                .is(crate::ns::DRAW, "frame")
                .then(|| c.child(crate::ns::DRAW, "text-box"))
                .flatten()
            {
                ("rect", tb)
            } else if let Some(p) = shape_preset(c) {
                (p, c)
            } else {
                continue;
            };
            let Some(img) = self.shape(c, preset, Some(text), depth + 1) else {
                continue;
            };
            let Some(shape) = img.shape else {
                continue;
            };
            let at = |n: &str| c.attr(SVG, n).and_then(parse_length).map_or(0, emu);
            members.push(crate::group::Member {
                x: at("x"),
                y: at("y"),
                width: img.width.0,
                height: img.height.0,
                shape: *shape,
            });
        }
        let x0 = members.iter().map(|m| m.x).min()?;
        let y0 = members.iter().map(|m| m.y).min()?;
        let x1 = members.iter().map(|m| m.x + m.width).max()?;
        let y1 = members.iter().map(|m| m.y + m.height).max()?;
        for m in &mut members {
            m.x -= x0;
            m.y -= y0;
        }
        let frame = ((x1 - x0).max(1), (y1 - y0).max(1));
        let xml = crate::group::drawing(&members, frame);
        let key = {
            let mut media = self.media.borrow_mut();
            let n = media
                .parts
                .keys()
                .filter(|k| bo_model::diagram::is_group_name(k))
                .count();
            let key = bo_model::diagram::group_name("/word", n + 1);
            media.parts.insert(key.clone(), Arc::new(xml.into_bytes()));
            key
        };
        let (_, _, mut anchor, _) = self.placement(g);
        if let Some(a) = &mut anchor {
            a.x = Emu(x0);
            a.y = Emu(y0);
        }
        Some(Image {
            label: None,
            media: key,
            width: Emu(frame.0),
            height: Emu(frame.1),
            anchor,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            src: None,
        })
    }

    /// A frame with a formula object (§10.4.6 draw:object, §14.5 math:math) as an Office Math
    /// zone.
    fn equation(&self, frame: &Element) -> Option<String> {
        let href = frame
            .child(crate::ns::DRAW, "object")?
            .attr(crate::ns::XLINK, "href")?;
        let dir = href.strip_prefix("./").unwrap_or(href);
        let part = format!("{}/content.xml", dir.trim_end_matches('/'));
        bo_math::mathml::from_mathml(self.pkg.file(&part)?)
    }

    /// A frame with a chart object (§10.4.6 draw:object, §11 Charts).
    fn chart(&self, frame: &Element) -> Option<Image> {
        self.media.borrow().charts.as_ref()?;
        let href = frame
            .child(crate::ns::DRAW, "object")?
            .attr(crate::ns::XLINK, "href")?;
        let dir = href.strip_prefix("./").unwrap_or(href);
        let part = format!("{}/content.xml", dir.trim_end_matches('/'));
        let xml = dom::parse(self.pkg.file(&part)?, &part).ok()?;
        let chart = crate::ods_chart::own_chart(&xml)?;
        let img = self.picture(frame).unwrap_or_else(|| {
            let (width, height, anchor, rotation) = self.placement(frame);
            Image {
                label: None,
                media: format!("/word/charts/{}.xml", part.replace(['/', ' '], "-")),
                width,
                height,
                anchor,
                crop: None,
                rotation,
                description: description(frame),
                shape: None,
                format: None,
                ole: None,
                src: None,
            }
        });
        let mut media = self.media.borrow_mut();
        media.charts.as_mut()?.insert(img.media.clone(), chart);
        Some(img)
    }

    /// A phonetic guide (§6.4 text:ruby) in text formatted as `around`.
    fn ruby(&self, e: &Element, around: &RunProps) -> Option<String> {
        let text = e.child(TEXT, "ruby-text");
        let own = |n: &str| e.attr(crate::ns::BO, n);
        let num = |n: &str| own(n).and_then(|v| v.parse().ok());
        let base_size = num("base-size").or_else(|| around.size.map(|s| s.0));
        let size = text
            .and_then(|t| t.attr(TEXT, "style-name"))
            .and_then(|n| self.styles.span(Some(n), &RunProps::default()).size)
            .map(|s| s.0);
        let style = self.styles.resolve("ruby", e.attr(TEXT, "style-name"));
        Some(
            crate::odt_objects::Ruby {
                base: flat_text(e.child(TEXT, "ruby-base")?),
                guide: text.map(flat_text).unwrap_or_default(),
                align: crate::odt_objects::Ruby::align_of(style.table.ruby_align.as_deref()),
                size: size.or(base_size.map(|s| s / 2)).unwrap_or(10),
                raise: num("raise"),
                base_size,
                lang: own("lang").map(str::to_owned),
            }
            .to_xml(),
        )
    }

    /// `draw:frame` holding a `draw:image` of the package (ODF 1.3 Part 3, §10.4.2, §10.4.4):
    /// as-character frames are inline pictures, others float from the paragraph.
    fn picture(&self, frame: &Element) -> Option<Image> {
        let href = frame
            .child(crate::ns::DRAW, "image")?
            .attr(crate::ns::XLINK, "href")?;
        let path = href.strip_prefix("./").unwrap_or(href);
        let key = {
            let mut media = self.media.borrow_mut();
            if let Some(k) = media.by_path.get(path) {
                k.clone()
            } else {
                let bytes = self.pkg.file(path)?;
                let ext = path
                    .rsplit_once('.')
                    .map(|(_, e)| e.to_ascii_lowercase())
                    .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
                    .unwrap_or_else(|| "bin".into());
                let k = format!("/word/media/image{}.{ext}", media.parts.len() + 1);
                media.parts.insert(k.clone(), Arc::new(bytes.to_vec()));
                media.by_path.insert(path.to_owned(), k.clone());
                k
            }
        };
        let (width, height, anchor, rotation) = self.placement(frame);
        // §20.186 fo:clip
        let clip = self
            .styles
            .resolve("graphic", frame.attr(crate::ns::DRAW, "style-name"))
            .table
            .clip;
        let crop = clip.and_then(|c| {
            let media = self.media.borrow();
            crate::picture::crop(&c, media.parts.get(&key)?)
        });
        Some(Image {
            label: None,
            media: key,
            width,
            height,
            anchor,
            crop,
            rotation,
            description: description(frame),
            shape: None,
            format: None,
            ole: None,
            src: None,
        })
    }

    /// A text box (`draw:frame` with `draw:text-box`, §10.4.3) or a shape (§10.6.1
    /// draw:custom-shape, §10.3.2 draw:rect, §10.3.4 draw:ellipse) with the paragraphs it
    /// holds, as a shape carried by an empty picture.
    fn shape(
        &mut self,
        el: &Element,
        preset: &str,
        text: Option<&Element>,
        depth: usize,
    ) -> Option<Image> {
        if depth > dom::MAX_DEPTH || self.in_shape {
            return None;
        }
        let (width, height, anchor, rotation) = self.placement(el);
        let g = self
            .styles
            .resolve("graphic", el.attr(crate::ns::DRAW, "style-name"))
            .table;
        let emu = |t: Twips| Emu(i64::from(t.0) * 635);
        let blocks = text.and_then(|t| {
            let lists = std::mem::take(&mut self.lists);
            self.in_shape = true;
            self.cells.push(Vec::new());
            self.block(t, depth + 1);
            let blocks = self.cells.pop().unwrap_or_default();
            self.in_shape = false;
            self.lists = lists;
            (!blocks.is_empty() || preset == "rect").then_some(blocks)
        });
        let geometry = el.child(crate::ns::DRAW, "enhanced-geometry");
        let flag = |n: &str| geometry.and_then(|g| g.attr(crate::ns::DRAW, n)) == Some("true");
        // DrawingML defaults: 0.1" / 0.05" insets (§21.1.2.1.1).
        let defaults = [91_440, 45_720, 91_440, 45_720];
        let mut insets = [Emu(0); 4];
        for (k, d) in insets.iter_mut().enumerate() {
            *d = g.padding[k].map_or(Emu(defaults[k]), emu);
        }
        let shape = bo_model::Shape {
            preset: preset.to_owned(),
            fill: g.fill,
            line: g.stroke.map(|(w, color)| bo_model::ShapeLine {
                width: emu(w),
                color,
                dash: None,
            }),
            flip_h: flag("mirror-horizontal"),
            flip_v: flag("mirror-vertical"),
            text: blocks,
            insets,
            anchor: match g.text_anchor.as_deref() {
                Some("middle") => bo_model::TextAnchor::Center,
                Some("bottom") => bo_model::TextAnchor::Bottom,
                _ => bo_model::TextAnchor::Top,
            },
            ..bo_model::Shape::default()
        };
        Some(Image {
            label: None,
            media: String::new(),
            width,
            height,
            anchor,
            crop: None,
            rotation,
            description: description(el),
            shape: Some(Box::new(shape)),
            format: None,
            ole: None,
            src: None,
        })
    }

    /// Size and anchoring of a frame or shape (§19.27 text:anchor-type, svg:x / svg:y,
    /// svg:width / svg:height) with the wrap of its graphic style.
    fn placement(&self, frame: &Element) -> (Emu, Emu, Option<Anchor>, i32) {
        let len = |n: &str| {
            frame
                .attr(SVG, n)
                .and_then(parse_length)
                .unwrap_or_default()
        };
        let emu = |t: Twips| Emu(i64::from(t.0) * 635);
        let g = self
            .styles
            .resolve("graphic", frame.attr(crate::ns::DRAW, "style-name"))
            .table;
        let anchor = (frame.attr(TEXT, "anchor-type") != Some("as-char")).then(|| {
            let rel = |r: Option<&String>, other: &str| match r.map(String::as_str) {
                Some("page") => "page".to_owned(),
                Some("page-content") => "margin".to_owned(),
                _ => other.to_owned(),
            };
            Anchor {
                h_relative: rel(g.rel.0.as_ref(), "column"),
                v_relative: rel(g.rel.1.as_ref(), "paragraph"),
                x: emu(len("x")),
                y: emu(len("y")),
                wrap: match g.wrap.as_deref() {
                    Some("none") => Wrap::TopAndBottom,
                    Some("run-through") | None => Wrap::None,
                    Some(_) => Wrap::Square,
                },
                behind: g.run_through.as_deref() == Some("background"),
                dist: g.margins.map(|m| emu(m.unwrap_or_default())),
                ..Anchor::default()
            }
        });
        let (width, height) = (emu(len("width")), emu(len("height")));
        let mut anchor = anchor;
        let mut rotation = 0;
        // §19.228 draw:transform
        if let Some(t) = frame.attr(crate::ns::DRAW, "transform") {
            let (angle, to) = crate::odp_shapes::transform(t);
            #[allow(clippy::cast_possible_truncation)] // below 21 600 000
            {
                let turn = (-angle.to_degrees()).rem_euclid(360.0) * 60_000.0;
                rotation = turn.round() as i32 % 21_600_000;
            }
            if let (Some(a), Some((x, y))) = (&mut anchor, to) {
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                {
                    let (hw, hh) = (width.0 as f64 / 2.0, height.0 as f64 / 2.0);
                    let cx = x as f64 + hw * angle.cos() + hh * angle.sin();
                    let cy = y as f64 - hw * angle.sin() + hh * angle.cos();
                    a.x = Emu((cx - hw).round() as i64);
                    a.y = Emu((cy - hh).round() as i64);
                }
            }
        }
        (width, height, anchor, rotation)
    }

    fn paragraph(&mut self, el: &Element) {
        let style = self
            .styles
            .resolve("paragraph", el.attr(TEXT, "style-name"));
        let (mut props, text, named) = self.styles.direct(el.attr(TEXT, "style-name"));
        if let Some(master) = &style.master_page {
            self.start_master(master, style.page_number);
        }
        if let Some(n) = style.line_number {
            if self.cells.is_empty() && !self.in_note && !self.in_shape {
                if std::mem::take(&mut self.after_inline) {
                    self.continuous_section(None);
                }
                let i = self.sections.len().saturating_sub(1);
                if self.line_restarts.len() <= i {
                    self.line_restarts.resize(i + 1, None);
                }
                if self.line_restarts[i].is_none()
                    && self.sections.get(i).is_some_and(|s| s.blocks.is_empty())
                {
                    self.line_restarts[i] = Some(n);
                }
            }
        }
        let mut b = RunBuilder {
            runs: Vec::new(),
            last_space: true,
            apart: false,
            ins: self.ins.take(),
            format: self.format.take(),
            para_change: None,
            base: text.clone(),
        };
        let outer = self.paragraphs;
        self.count += 1;
        self.paragraphs = self.count;
        self.inline(el, &text, &mut b, 0);
        // The result of a field that goes on in the next paragraph began in this one.
        for f in self.fields.iter_mut().rev() {
            if let OpenField::Code(at) = f {
                if let Some((_, i)) = at.filter(|(p, _)| *p == self.paragraphs) {
                    *at = None;
                    b.runs.insert(i.min(b.runs.len()), separator(&text));
                }
            }
        }
        self.paragraphs = outer;
        self.ins.clone_from(&b.ins);
        self.format.clone_from(&b.format);
        // A paragraph whose end is in an insertion was inserted with it.
        props.mark_ins = crate::odt_revision::read_mark(el, "mark-inserted", &mut self.revisions)
            .or_else(|| b.ins.clone());
        props.mark_del = crate::odt_revision::read_mark(el, "mark-deleted", &mut self.revisions);
        let para_change = b.para_change.take();
        let mut runs = b.finish();
        fields::collapse(&mut runs);
        if let Some(dc) = &style.drop_cap {
            if let Some(cap) = self.split_drop_cap(&mut runs, dc) {
                self.push(cap);
            }
        }
        if runs.is_empty() && text != RunProps::default() {
            mark_run(&mut props, &text);
        }
        if let Some(b) = style.break_after {
            // §20.184 fo:break-after ↔ a trailing page or column break in the model.
            runs.push(Run {
                props: RunProps::default(),
                content: vec![b],
            });
        }
        // Controls around this and other paragraphs (ECMA-376 Part 1, §17.5.2.29).
        let marker = |c| Run {
            props: RunProps::default(),
            content: vec![c],
        };
        let (starts, ends) = fields::read_controls_around(el);
        runs.splice(
            0..0,
            (starts.into_iter()).map(|c| marker(RunContent::ControlStart(Box::new(c)))),
        );
        runs.extend((0..ends).map(|_| marker(RunContent::ControlEnd(true))));
        // §19 text:outline-level of a text:h whose style has another level.
        if el.name == "h" {
            let level = el
                .attr(TEXT, "outline-level")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| (1..=9).contains(n))
                .map(|n| n - 1);
            let of_style = named
                .as_ref()
                .and_then(|id| self.styles.sheet.resolve_paragraph(id).0.outline_level);
            if level != of_style {
                props.outline_level = level;
            }
        }
        props.style = named;
        let sheet = &self.styles.sheet;
        let id = props
            .style
            .as_deref()
            .or_else(|| {
                sheet
                    .default_of(bo_model::StyleKind::Paragraph)
                    .map(|s| s.id.as_str())
            })
            .filter(|_| self.styles.any_tabs || !self.styles.numbering.nums.is_empty());
        let of_style = id
            .map(|id| sheet.resolve_paragraph(id).0)
            .unwrap_or_default();
        let style_num = of_style
            .num
            .zip(id)
            .map(|(n, id)| self.styles.numbering.level_for_style(n, id));
        let mut left = None;
        // A paragraph outside a list has no number, whatever list its style names (§5.3.1).
        props.num = style_num.map(|_| NumRef { num_id: 0, ilvl: 0 });
        if self.lists.last().is_some_and(|l| l.1) {
            let num = self.list_ref();
            left = num
                .and_then(|n| self.numbering.level(n))
                .and_then(|l| l.ppr.indent_left);
            props.num = num.filter(|_| num != style_num);
            // Indents of the paragraph's named style win over those of its list level.
            props.indent_left = props.indent_left.or(style.para.indent_left);
            props.indent_first_line = props.indent_first_line.or(style.para.indent_first_line);
            for l in &mut self.lists {
                l.1 = false;
            }
        }
        if self.styles.any_tabs {
            let base = of_style.inherit(&self.styles.default_para).tabs;
            let tabs = self.styles.tabs(el.attr(TEXT, "style-name"), left);
            props.tabs = own_tabs(&tabs, base.as_deref().unwrap_or_default());
        }
        props.change = para_change.and_then(|id| self.old_paragraph(&id, &props));
        self.push(Block::Paragraph(Paragraph::new(props, runs)));
    }

    /// The change `id` of the formatting of a paragraph that is now `props`.
    fn old_paragraph(&self, id: &str, props: &ParaProps) -> Option<Box<bo_model::ParaPropsChange>> {
        let c = self.changes.get(id)?;
        let (style, level) = c.old_para.as_ref()?;
        let (mut old, _, named) = self.styles.direct(Some(style));
        old.style = named;
        old.num = level.zip(props.num).map(|(ilvl, n)| NumRef { ilvl, ..n });
        if self.styles.any_tabs {
            let sheet = &self.styles.sheet;
            let base = (old.style.as_deref())
                .map(|id| sheet.resolve_paragraph(id).0)
                .unwrap_or_default()
                .inherit(&self.styles.default_para)
                .tabs;
            let tabs = self.styles.tabs(Some(style), None);
            old.tabs = own_tabs(&tabs, base.as_deref().unwrap_or_default());
        }
        Some(Box::new(bo_model::ParaPropsChange {
            info: c.mark.info.clone(),
            old,
        }))
    }

    /// `text:bookmark`, `text:bookmark-start` or `text:bookmark-end` (ODF 1.3 Part 3, §6.2.1) as
    /// the `w:bookmarkStart` / `w:bookmarkEnd` markup of the model (ECMA-376 Part 1,
    /// §17.13.6); in the body only, at most 100 000.
    fn bookmark(&mut self, e: &Element, props: &RunProps, b: &mut RunBuilder) {
        if self.in_note || self.in_shape {
            return;
        }
        let Some(name) = e.attr(TEXT, "name").filter(|n| !n.is_empty()) else {
            return;
        };
        let start = |id: usize| {
            format!(
                r#"<w:bookmarkStart w:id="{id}" w:name="{}"/>"#,
                crate::dom::escape(name)
            )
        };
        let end = |id: usize| format!(r#"<w:bookmarkEnd w:id="{id}"/>"#);
        let mut out = Vec::new();
        if e.name != "bookmark-end" {
            if self.bookmark_ids.contains_key(name) || self.bookmark_ids.len() >= 100_000 {
                return;
            }
            let id = self.bookmark_ids.len();
            self.bookmark_ids.insert(name.to_owned(), (id, true));
            out.push(start(id));
        }
        if e.name != "bookmark-start" {
            match self.bookmark_ids.get_mut(name) {
                Some((id, open)) if *open => {
                    *open = false;
                    out.push(end(*id));
                }
                _ => {}
            }
        }
        for xml in out {
            b.push(props, RunContent::Markup(bo_model::Raw::new(xml, 0)));
        }
    }

    /// The comment of an `office:annotation` (ODF 1.3 Part 3, §14.1): `dc:creator`, `dc:date`,
    /// `meta:creator-initials` and its paragraphs; its id, or `None` inside notes and shapes or
    /// past 10 000 comments.
    fn annotation(&mut self, el: &Element, depth: usize) -> Option<i32> {
        if depth > dom::MAX_DEPTH || self.in_note || self.in_shape || self.comments.len() >= 10_000
        {
            return None;
        }
        let text = |ns: &str, name: &str| {
            el.child(ns, name)
                .map(|c| {
                    c.children
                        .iter()
                        .filter_map(|n| match n {
                            Node::Text(t) => Some(t.as_str()),
                            Node::Element(_) => None,
                        })
                        .collect::<String>()
                        .trim()
                        .to_owned()
                })
                .filter(|t| !t.is_empty())
        };
        let lists = std::mem::take(&mut self.lists);
        self.in_note = true;
        self.cells.push(Vec::new());
        self.block(el, depth + 1);
        let blocks = self.cells.pop().unwrap_or_default();
        self.in_note = false;
        self.lists = lists;
        let id = i32::try_from(self.comments.len()).ok()?;
        let name = el
            .attr(OFFICE, "name")
            .or_else(|| el.attr(crate::ns::BO, "name"))
            .unwrap_or_default();
        let parent = el.attr(LOEXT, "parent-name").unwrap_or_default();
        self.threads.push((name.to_owned(), parent.to_owned()));
        self.comments.push(bo_model::Comment {
            id,
            done: el.attr(LOEXT, "resolved") == Some("true"),
            author: text(crate::ns::DC, "creator").unwrap_or_default(),
            initials: text(crate::ns::META, "creator-initials"),
            date: text(crate::ns::DC, "date"),
            blocks,
            ..bo_model::Comment::default()
        });
        Some(id)
    }

    /// A footnote or endnote (ODF 1.3 Part 3, §6.3 `text:note`): its body becomes a note of
    /// the document, opened by the note's number mark, and the text gets a reference.
    fn note(&mut self, el: &Element, props: &RunProps, b: &mut RunBuilder, depth: usize) {
        let Some(body) = el.child(TEXT, "note-body") else {
            return;
        };
        if depth > dom::MAX_DEPTH || self.in_note {
            return;
        }
        let endnote = el.attr(TEXT, "note-class") == Some("endnote");
        let lists = std::mem::take(&mut self.lists);
        self.in_note = true;
        self.cells.push(Vec::new());
        self.block(body, depth);
        let mut blocks = self.cells.pop().unwrap_or_default();
        self.in_note = false;
        self.lists = lists;
        let sup = RunProps {
            vert_align: Some(VertAlign::Superscript),
            ..RunProps::default()
        };
        if let Some(Block::Paragraph(p)) = blocks.first_mut() {
            p.runs.insert(0, Run::text(" ", RunProps::default()));
            p.runs.insert(
                0,
                Run {
                    props: sup,
                    content: vec![RunContent::NoteMark],
                },
            );
        }
        let notes = if endnote {
            &mut self.endnotes
        } else {
            &mut self.footnotes
        };
        let id = i32::try_from(notes.len()).unwrap_or(i32::MAX - 1) + 1;
        notes.insert(id, blocks);
        let reference = RunProps {
            vert_align: Some(VertAlign::Superscript),
            ..props.clone()
        };
        b.last_space = false;
        b.push(
            &reference,
            if endnote {
                RunContent::EndnoteRef(id)
            } else {
                RunContent::FootnoteRef(id)
            },
        );
    }

    /// A `text:list` (ODF 1.3 Part 3, §5.3.1): its style is its own or its parent list's.
    fn list(&mut self, el: &Element, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        let style = el
            .attr(TEXT, "style-name")
            .map(str::to_owned)
            .or_else(|| self.lists.last().and_then(|l| l.0.clone()));
        let num = match &style {
            Some(name) if self.lists.is_empty() => self.list_num(el, name),
            _ => None,
        };
        self.lists.push((style, false, num));
        self.block(el, depth);
        self.lists.pop();
    }

    /// The numbering instance of an outermost list with the style `name`: that of the list it
    /// continues (§19.785 text:continue-list, §19.786 text:continue-numbering), else one that
    /// starts again when the style was used before.
    fn list_num(&mut self, el: &Element, name: &str) -> Option<i32> {
        let before = self.lists_by_style.get(name).copied();
        let continued = el
            .attr(TEXT, "continue-list")
            .and_then(|id| self.lists_by_id.get(id))
            .copied();
        let num = if let Some(num) = continued.filter(|n| self.of_style(name, *n)) {
            num
        } else if let Some(num) = before
            .filter(|_| continued.is_some() || el.attr(TEXT, "continue-numbering") == Some("true"))
        {
            num
        } else {
            let known = self.list_ids.contains_key(name);
            let own = self
                .styles
                .list_id(name, &mut self.list_ids, &mut self.numbering)?;
            if before.is_some() {
                self.restarted(own)
            } else {
                if let Some(other) = continued.filter(|_| !known) {
                    self.share_definition(own, other);
                }
                own
            }
        };
        self.lists_by_style.insert(name.to_owned(), num);
        if let Some(id) = el.attr("http://www.w3.org/XML/1998/namespace", "id") {
            self.lists_by_id.insert(id.to_owned(), num);
        }
        Some(num)
    }

    /// Whether the numbering instance `num` was made from the list style `name`.
    fn of_style(&self, name: &str, num: i32) -> bool {
        let of = |n: i32| self.numbering.abstract_of(n);
        self.list_ids
            .get(name)
            .is_some_and(|own| of(*own).is_some() && of(*own) == of(num))
    }

    /// A numbering instance with the definition of `own` that starts again (ECMA-376 Part 1,
    /// §17.9.26 startOverride); `own` itself when it has bullets only.
    fn restarted(&mut self, own: i32) -> i32 {
        let Some(definition) = self.numbering.abstract_of(own) else {
            return own;
        };
        let starts: Vec<(u8, i32)> = self
            .numbering
            .abstracts
            .iter()
            .filter(|a| a.id == definition)
            .flat_map(|a| &a.levels)
            .filter(|l| l.format != NumFormat::Bullet)
            .map(|l| (l.ilvl, l.start))
            .collect();
        if starts.is_empty() {
            return own;
        }
        let id = self.numbering.next_num_id();
        self.numbering.nums.push(Num {
            id,
            abstract_id: definition,
            start_overrides: starts,
        });
        // The id is taken: a list style read later gets another one.
        self.list_ids.insert(format!("\u{0}{id}"), id);
        id
    }

    /// Lets `num` count with `other` when both have the same levels.
    fn share_definition(&mut self, num: i32, other: i32) {
        let n = &self.numbering;
        let (Some(a), Some(b)) = (n.abstract_of(num), n.abstract_of(other)) else {
            return;
        };
        let levels = |id: i32| n.abstracts.iter().find(|x| x.id == id).map(|x| &x.levels);
        if a == b || levels(a) != levels(b) {
            return;
        }
        self.numbering.abstracts.retain(|x| x.id != a);
        for x in &mut self.numbering.nums {
            if x.id == num {
                x.abstract_id = b;
            }
        }
    }

    /// The numbering of a list paragraph at the current depth.
    fn list_ref(&mut self) -> Option<NumRef> {
        let num_id = self.lists.first()?.2?;
        let ilvl = u8::try_from(self.lists.len() - 1).ok().filter(|l| *l < 9)?;
        Some(NumRef { num_id, ilvl })
    }

    fn push(&mut self, b: Block) {
        if let Some(cell) = self.cells.last_mut() {
            cell.push(b);
            return;
        }
        if std::mem::take(&mut self.after_inline) {
            self.continuous_section(None);
        }
        if let Some(sec) = self.sections.last_mut() {
            sec.blocks.push(b);
        }
    }

    /// Where the next block goes: the section and the index in it (in a cell, 0 and the index).
    fn end_of_text(&self) -> (usize, usize) {
        match (self.cells.last(), self.sections.last()) {
            (Some(cell), _) => (0, cell.len()),
            (None, Some(s)) => (self.sections.len() - 1, s.blocks.len()),
            (None, None) => (0, 0),
        }
    }

    /// The paragraph at a place of [`Self::end_of_text`].
    fn paragraph_at(&mut self, (section, i): (usize, usize)) -> Option<&mut Paragraph> {
        let blocks = match self.cells.last_mut() {
            Some(cell) => cell,
            None => &mut self.sections.get_mut(section)?.blocks,
        };
        match blocks.get_mut(i) {
            Some(Block::Paragraph(p)) => Some(p),
            _ => None,
        }
    }

    /// Puts a TOC field `code` around the paragraphs from `from` to the last one.
    fn toc_field(&mut self, code: &str, from: (usize, usize)) {
        let mut first = from;
        let full = |s: &Section| s.blocks.len() <= from.1;
        if self.cells.is_empty() && self.sections.get(from.0).is_some_and(full) {
            // The entries began a section of their own.
            first = (from.0 + 1, 0);
        }
        let (section, count) = self.end_of_text();
        let Some(last) = count.checked_sub(1).map(|i| (section, i)) else {
            return;
        };
        if last < first || self.paragraph_at(last).is_none() {
            return;
        }
        if let Some(p) = self.paragraph_at(first) {
            crate::odt_toc::begin(p, code);
            if let Some(p) = self.paragraph_at(last) {
                crate::odt_toc::end(p);
            }
        }
    }

    /// Start a section on the same page (ECMA-376 Part 1, §17.18.77 continuous) with `columns`
    /// of its own (a `text:section`) or the page's (`None`).
    fn continuous_section(&mut self, columns: Option<bo_model::Columns>) {
        let Some(last) = self.sections.last() else {
            return;
        };
        if self.sections.len() >= 10_000 {
            return;
        }
        let own = columns.is_some();
        if last.blocks.is_empty() {
            // An empty section takes the columns.
            if let (Some(c), Some(sec)) = (columns, self.sections.last_mut()) {
                sec.columns = c;
                if let Some(f) = self.inline.last_mut() {
                    *f = true;
                }
            }
            return;
        }
        let page = last.page;
        let master = self.section_masters.last().cloned().flatten();
        self.sections.push(Section {
            page,
            break_type: bo_model::SectionBreak::Continuous,
            columns: columns.unwrap_or_default(),
            ..Section::default()
        });
        self.section_masters.push(master);
        self.inline.push(own);
    }

    /// The drop cap paragraph (ECMA-376 Part 1, §17.3.1.11 framePr w:dropCap="drop") of a
    /// paragraph with `style:drop-cap` (ODF 1.3 Part 3, §17.9): its first letters (or word)
    /// taken out of `runs`, in the drop cap's text style; without a font size of its own the
    /// letters are `lines` times the size of the text.
    fn split_drop_cap(&self, runs: &mut Vec<Run>, dc: &DropCapDef) -> Option<Block> {
        let text: String = runs
            .iter()
            .flat_map(|r| &r.content)
            .map_while(|c| match c {
                RunContent::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        let n = match dc.length {
            Some(n) => n.min(text.chars().count()),
            None => text.chars().take_while(|c| !c.is_whitespace()).count(),
        };
        if n == 0 {
            return None;
        }
        let mut head = Vec::new();
        let mut left = n;
        while left > 0 && !runs.is_empty() {
            let Some(RunContent::Text(t)) = runs[0].content.first().cloned() else {
                break;
            };
            let count = t.chars().count();
            if count <= left {
                let mut r = runs[0].clone();
                r.content = vec![RunContent::Text(t)];
                head.push(r);
                runs[0].content.remove(0);
                if runs[0].content.is_empty() {
                    runs.remove(0);
                }
                left -= count;
            } else {
                let at = t.char_indices().nth(left).map_or(t.len(), |(i, _)| i);
                head.push(Run {
                    props: runs[0].props.clone(),
                    content: vec![RunContent::Text(t[..at].to_owned())],
                });
                runs[0].content[0] = RunContent::Text(t[at..].to_owned());
                left = 0;
            }
        }
        let own = dc
            .style
            .as_deref()
            .map(|n| self.styles.resolve("text", Some(n)).text);
        for r in &mut head {
            if let Some(o) = &own {
                r.props = o.inherit(&r.props);
            }
            if r.props.size.is_none() {
                // 11 pt text: a letter `lines` lines high.
                r.props.size = Some(HalfPoints(22 * u32::from(dc.lines) * 5 / 4));
            }
        }
        Some(Block::Paragraph(Paragraph::new(
            ParaProps {
                frame: Some(bo_model::FrameProps {
                    drop_cap: bo_model::DropCap::Drop,
                    lines: dc.lines,
                    h_space: dc.distance,
                    text_anchor: false,
                }),
                keep_next: Some(true),
                space_after: Some(Twips(0)),
                ..ParaProps::default()
            },
            head,
        )))
    }

    /// A block of the body whose style names a master page starts a section with that page.
    fn start_master(&mut self, master: &str, page_number: Option<u32>) {
        if !self.cells.is_empty() {
            return;
        }
        let has_content = self.sections.iter().any(|s| !s.blocks.is_empty());
        if let Some(page) = self.styles.page(master) {
            if has_content {
                self.sections.push(Section {
                    page,
                    page_number_start: page_number,
                    ..Section::default()
                });
                self.section_masters.push(Some(master.to_owned()));
                self.inline.push(false);
                self.after_inline = false;
            } else if let Some(first) = self.sections.first_mut() {
                first.page = page;
                first.page_number_start = page_number;
                if let Some(m) = self.section_masters.first_mut() {
                    *m = Some(master.to_owned());
                }
            }
        }
    }

    /// Columns (width per column) and rows (`header`) of a table, through column and row
    /// groups (ODF 1.3 Part 3, §9.1.2–§9.1.11).
    fn table_parts<'e>(
        &self,
        el: &'e Element,
        cols: &mut Vec<Option<Twips>>,
        rows: &mut Vec<(&'e Element, bool, bool)>,
        header: bool,
        depth: usize,
    ) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for e in el.elements() {
            if e.ns != TABLE {
                continue;
            }
            match e.name.as_str() {
                "table-column" => {
                    let w = self
                        .styles
                        .resolve("table-column", e.attr(TABLE, "style-name"))
                        .table
                        .column_width;
                    let n = repeat(e, "number-columns-repeated")
                        .min(MAX_TABLE_CELLS - cols.len().min(MAX_TABLE_CELLS));
                    cols.extend(std::iter::repeat_n(w, n));
                }
                // Column and row groups (§9.1.10–§9.1.12, §9.1.7–§9.1.9).
                "table-columns"
                | "table-header-columns"
                | "table-column-group"
                | "table-rows"
                | "table-row-group" => {
                    self.table_parts(e, cols, rows, header, depth + 1);
                }
                "table-row" => {
                    let n = repeat(e, "number-rows-repeated")
                        .min(MAX_TABLE_CELLS - rows.len().min(MAX_TABLE_CELLS));
                    rows.extend((0..n).map(|k| (e, header, k > 0)));
                }
                "table-header-rows" => self.table_parts(e, cols, rows, true, depth + 1),
                _ => {}
            }
        }
    }

    /// Whether `n` more blocks may be made by repeating.
    fn repeat(&mut self, n: usize) -> bool {
        let left = self.repeats.checked_sub(n);
        self.repeats = left.unwrap_or(0);
        left.is_some()
    }

    /// The tracked changes of the cell `e`.
    fn cell_changes(&mut self, e: &Element, props: &mut CellProps) {
        let styles = self.styles;
        crate::odt_revision::read_cell(e, props, &mut self.revisions, |style| {
            cell_props(styles.resolve("table-cell", Some(style)).table)
        });
    }

    /// `table:table` (§9.1.2) → a table: spans and covered cells (§9.1.4, §9.1.5) become grid
    /// spans and vertical merges.
    fn table(&mut self, el: &Element, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        let ts = self.styles.resolve("table", el.attr(TABLE, "style-name"));
        if let Some(master) = &ts.master_page {
            self.start_master(master, ts.page_number);
        }
        let mut cols = Vec::new();
        let mut parts = Vec::new();
        let mut padding = None;
        self.table_parts(el, &mut cols, &mut parts, false, depth);
        // Per grid column: rows still covered by a vertical span above, and its width.
        let mut down: Vec<(usize, usize)> = Vec::new();
        // Borders of the merged cell that starts in a grid column.
        let mut merged: HashMap<usize, Borders> = HashMap::new();
        let mut rows = Vec::with_capacity(parts.len());
        let mut row_weight = 0;
        for (re, header, again) in parts {
            if again && !self.repeat(row_weight) {
                continue;
            }
            let rs = self
                .styles
                .resolve("table-row", re.attr(TABLE, "style-name"))
                .table;
            let mut cells = Vec::new();
            let mut g = 0usize;
            let mut skip = 0usize;
            let mut started = Vec::new();
            for c in re.elements() {
                if c.is(TABLE, "covered-table-cell") {
                    let n = repeat(c, "number-columns-repeated");
                    for _ in 0..n.min(MAX_TABLE_CELLS) {
                        if skip > 0 {
                            skip -= 1;
                        } else if let Some(&(rest, span)) = down.get(g).filter(|d| d.0 > 0) {
                            let _ = rest;
                            let mut props = CellProps {
                                grid_span: u32::try_from(span).unwrap_or(1),
                                v_merge: Some(VMerge::Continue),
                                // Each part of a merged cell draws its own sides.
                                borders: merged.get(&g).cloned(),
                                ..CellProps::default()
                            };
                            self.cell_changes(c, &mut props);
                            if n == 1 {
                                props.controls = fields::read_controls_around(c).0;
                            }
                            cells.push(Cell {
                                props,
                                blocks: vec![Block::Paragraph(Paragraph::new(
                                    ParaProps::default(),
                                    Vec::new(),
                                ))],
                            });
                            skip = span - 1;
                            g += span;
                        } else {
                            g += 1;
                        }
                    }
                } else if c.is(TABLE, "table-cell") {
                    let span = attr_count(c, "number-columns-spanned").clamp(1, 64);
                    let rows_down = attr_count(c, "number-rows-spanned").clamp(1, MAX_TABLE_CELLS);
                    let cs = self
                        .styles
                        .resolve("table-cell", c.attr(TABLE, "style-name"))
                        .table;
                    // The cell margins of the table are those of its first cell.
                    padding = padding.or(cs.cell_padding);
                    self.cells.push(Vec::new());
                    self.block(c, depth + 1);
                    let mut blocks = self.cells.pop().unwrap_or_default();
                    if blocks.is_empty() {
                        blocks.push(Block::Paragraph(Paragraph::new(
                            ParaProps::default(),
                            Vec::new(),
                        )));
                    }
                    let mut props = CellProps {
                        grid_span: u32::try_from(span).unwrap_or(1),
                        v_merge: (rows_down > 1).then_some(VMerge::Restart),
                        ..cell_props(cs)
                    };
                    self.cell_changes(c, &mut props);
                    let n = repeat(c, "number-columns-repeated").min(MAX_TABLE_CELLS);
                    if n == 1 {
                        props.controls = fields::read_controls_around(c).0;
                    }
                    let cell = Cell { props, blocks };
                    let size = 1 + weight(&cell.blocks);
                    for k in 0..n {
                        if g >= MAX_TABLE_CELLS || (k > 0 && !self.repeat(size)) {
                            break;
                        }
                        if rows_down > 1 {
                            if down.len() <= g {
                                down.resize(g + 1, (0, 1));
                            }
                            down[g] = (rows_down - 1, span);
                            merged.remove(&g);
                            if let Some(b) = &cell.props.borders {
                                // Its top line is drawn once, over the first part.
                                merged.insert(
                                    g,
                                    Borders {
                                        top: None,
                                        ..b.clone()
                                    },
                                );
                            }
                            started.push(g);
                        }
                        cells.push(cell.clone());
                        g += span;
                    }
                    skip = span - 1;
                }
            }
            // A row read: vertical spans from rows above cover one row fewer.
            for (i, d) in down.iter_mut().enumerate() {
                if d.0 > 0 && !started.contains(&i) {
                    d.0 -= 1;
                }
            }
            let mut props = RowProps {
                header,
                cant_split: rs.keep_together,
                height: rs.row_height,
                ..RowProps::default()
            };
            crate::odt_revision::read_row(re, &mut props, &mut self.revisions);
            row_weight = 1 + cells.iter().map(|c| 1 + weight(&c.blocks)).sum::<usize>();
            if repeat(re, "number-rows-repeated") == 1 {
                (props.controls, props.controls_end) = fields::read_controls_around(re);
            }
            rows.push(Row { props, cells });
        }
        let grid = cols.into_iter().map(Option::unwrap_or_default).collect();
        let [l, r, top, bottom] = padding.unwrap_or(DEFAULT_PADDING);
        // §9.1.13 table:title, §9.1.14 table:desc
        let words = |n: &str| {
            el.child(TABLE, n)
                .map(flat_text)
                .filter(|t| !t.trim().is_empty())
        };
        self.push(Block::Table(Table {
            props: TableProps {
                width: ts.table.width,
                caption: words("title"),
                description: words("desc"),
                // ECMA-376 Part 1, §17.4.1 bidiVisual
                unknown: if ts.table.right_to_left {
                    vec![bo_model::Raw::new("<w:bidiVisual/>", 0)]
                } else {
                    Vec::new()
                },
                align: ts.table.align,
                indent: ts.table.indent,
                cell_margin: ([l, r] != DEFAULT_PADDING[..2]).then_some((l, r)),
                cell_margin_vertical: ([top, bottom] != DEFAULT_PADDING[2..])
                    .then_some((top, bottom)),
                // ODF columns have set widths (§17.16): never sized by content.
                fixed_layout: true,
                ..TableProps::default()
            },
            grid,
            rows,
            ..Table::default()
        }));
    }

    fn block(&mut self, el: &Element, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for e in el.elements() {
            match (e.ns.as_str(), e.name.as_str()) {
                // §5.1.3 text:p, §5.1.2 text:h
                (TEXT, "p" | "h") => self.paragraph(e),
                // §9.1.2 table:table
                (TABLE, "table") => self.table(e, depth + 1),
                // §5.3.1 text:list
                (TEXT, "list") => self.list(e, depth + 1),
                // §5.3.2 text:list-item: its first paragraph takes the label.
                (TEXT, "list-item") => {
                    if let Some(l) = self.lists.last_mut() {
                        l.1 = true;
                    }
                    self.block(e, depth + 1);
                }
                // §5.4 text:section of the body: a section on the same page with the columns
                // of its style (§17.11).
                (TEXT, "section") if depth == 0 && self.cells.is_empty() => {
                    let tw = self.sections.last().map_or(0, |s| {
                        s.page.width.0 - s.page.margin_left.0 - s.page.margin_right.0
                    });
                    let columns = e
                        .attr(TEXT, "style-name")
                        .and_then(|n| self.styles.section_columns.get(n))
                        .map_or_else(bo_model::Columns::default, |c| c.resolve(tw));
                    self.after_inline = false;
                    self.continuous_section(Some(columns));
                    self.block(e, depth + 1);
                    self.after_inline = true;
                }
                // §8.3 text:table-of-content: a TOC field around its entries.
                (TEXT, "table-of-content") => {
                    let from = self.end_of_text();
                    let outer = self.toc_from.replace(from);
                    self.block(e, depth + 1);
                    let from = std::mem::replace(&mut self.toc_from, outer);
                    if let Some((code, from)) = crate::odt_toc::code(e).zip(from) {
                        self.toc_field(&code, from);
                    }
                }
                // §8.2.3 text:index-title: the entries follow it.
                (TEXT, "index-title") => {
                    self.block(e, depth + 1);
                    if self.toc_from.is_some() {
                        self.toc_from = Some(self.end_of_text());
                    }
                }
                // Sections, indexes, list headers (no label): descend into their paragraphs.
                (
                    TEXT,
                    "list-header" | "section" | "index-body" | "alphabetical-index"
                    | "illustration-index" | "table-index" | "object-index" | "user-index"
                    | "bibliography",
                ) => self.block(e, depth + 1),
                _ => {}
            }
        }
    }
}

/// The model's properties of a cell style.
fn cell_props(cs: TableBits) -> CellProps {
    CellProps {
        shading: cs.background,
        v_align: cs.v_align,
        text_direction: cs.direction,
        borders: cs.borders,
        ..CellProps::default()
    }
}

/// Read an `.odt` package.
pub fn read_odt(bytes: &[u8]) -> Result<Document> {
    read(bytes, false).map(|r| r.0)
}

/// [`read_odt`] with the charts of the document by the media part of their frame; a chart
/// without a picture has a part name without bytes.
pub fn read_odt_with_charts(bytes: &[u8]) -> Result<(Document, BTreeMap<String, crate::OdpChart>)> {
    read(bytes, true)
}

fn read(bytes: &[u8], charts: bool) -> Result<(Document, BTreeMap<String, crate::OdpChart>)> {
    let pkg = OdfPackage::read(bytes)?;
    pkg.expect_mimetype(MIME_ODT)?;
    let content = dom::parse(pkg.require("content.xml")?, "content.xml")?;
    let styles_root = match pkg.file("styles.xml") {
        Some(s) => Some(dom::parse(s, "styles.xml")?),
        None => None,
    };
    let mut styles = Styles::default();
    if let Some(s) = &styles_root {
        styles.collect_fonts(s);
    }
    styles.collect_fonts(&content);
    if let Some(s) = &styles_root {
        if let Some(c) = s.child(OFFICE, "styles") {
            styles.collect(c, true);
        }
        if let Some(c) = s.child(OFFICE, "automatic-styles") {
            styles.collect(c, false);
        }
        styles.collect_masters(s);
    }
    if let Some(c) = content.child(OFFICE, "automatic-styles") {
        styles.collect(c, false);
    }
    styles.build_sheet();
    styles.build_text_styles();
    let text = content
        .child(OFFICE, "body")
        .and_then(|b| b.child(OFFICE, "text"))
        .ok_or_else(|| OdfError::Missing("office:body/office:text".into()))?;
    let mut reader = Reader {
        styles: &styles,
        sections: vec![Section {
            page: styles.default_page(),
            ..Section::default()
        }],
        cells: Vec::new(),
        lists: Vec::new(),
        lists_by_id: HashMap::new(),
        lists_by_style: HashMap::new(),
        list_ids: styles.list_ids.clone(),
        numbering: styles.numbering.clone(),
        section_masters: vec![None],
        footnotes: BTreeMap::new(),
        endnotes: BTreeMap::new(),
        in_note: false,
        in_shape: false,
        comments: Vec::new(),
        open_comments: HashMap::new(),
        changes: read_changes(text),
        threads: Vec::new(),
        ins: None,
        format: None,
        spaces: MAX_SPACES,
        repeats: MAX_REPEATED,
        revisions: FIRST_OWN_ID,
        bookmark_ids: HashMap::new(),
        inline: vec![false],
        after_inline: false,
        toc_from: None,
        fields: Vec::new(),
        paragraphs: 0,
        count: 0,
        line_restarts: Vec::new(),
        pkg: &pkg,
        media: RefCell::new(Media {
            charts: charts.then(BTreeMap::new),
            ..Media::default()
        }),
    };
    reader.block(text, 0);
    // Comment ranges whose office:annotation-end is missing end with the body.
    if !reader.open_comments.is_empty() {
        let mut ids: Vec<i32> = reader.open_comments.drain().map(|(_, id)| id).collect();
        ids.sort_unstable();
        let last = reader
            .sections
            .iter_mut()
            .rev()
            .flat_map(|s| s.blocks.iter_mut().rev())
            .find_map(|b| match b {
                Block::Paragraph(p) => Some(p),
                _ => None,
            });
        if let Some(p) = last {
            for id in ids {
                p.runs.push(Run {
                    props: RunProps::default(),
                    content: vec![RunContent::CommentEnd(id), RunContent::CommentRef(id)],
                });
            }
        }
    }
    // Line numbering (§16.31): each section with a numbered paragraph.
    let line_config = styles_root
        .as_ref()
        .and_then(|s| s.child(OFFICE, "styles"))
        .and_then(|c| c.child(TEXT, "linenumbering-configuration"))
        .filter(|l| l.attr(TEXT, "number-lines") != Some("false"))
        .map(|l| bo_model::LineNumbering {
            count_by: l
                .attr(TEXT, "increment")
                .and_then(|n| n.parse::<u16>().ok())
                .unwrap_or(1)
                .clamp(1, 100),
            start: 0,
            distance: l.attr(TEXT, "offset").and_then(parse_length),
            restart: if l.attr(TEXT, "restart-on-page") == Some("true") {
                bo_model::LineNumberRestart::NewPage
            } else {
                bo_model::LineNumberRestart::Continuous
            },
        });
    if let Some(config) = line_config {
        for (i, sec) in reader.sections.iter_mut().enumerate() {
            let paras: Vec<&mut Paragraph> = sec
                .blocks
                .iter_mut()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p),
                    _ => None,
                })
                .collect();
            let off = !paras.is_empty()
                && paras
                    .iter()
                    .all(|p| p.props.suppress_line_numbers == Some(true));
            if off {
                // The section is not numbered (rather than each of its paragraphs).
                for p in paras {
                    p.props.suppress_line_numbers = None;
                }
                continue;
            }
            let mut l = config;
            if let Some(n) = reader.line_restarts.get(i).copied().flatten() {
                l.start = n - 1;
                if i > 0 {
                    l.restart = bo_model::LineNumberRestart::NewSection;
                }
            }
            sec.line_numbers = Some(l);
        }
    }
    // Note numbering (§16.29), document-wide.
    let (mut footnote_pr, mut endnote_pr) = Default::default();
    if let Some(c) = styles_root.as_ref().and_then(|s| s.child(OFFICE, "styles")) {
        for n in c.children_named(TEXT, "notes-configuration") {
            if n.attr(TEXT, "note-class") == Some("endnote") {
                endnote_pr = note_props(n);
            } else {
                footnote_pr = note_props(n);
            }
        }
    }
    // Headers and footers of each section's master page (§16.9–§16.11).
    let mut even_and_odd = false;
    let mut pages = bo_model::PagesSettings::default();
    let mut background = None;
    if let Some(root) = &styles_root {
        let default_master = styles.masters.first().map(|(n, _)| n.clone());
        let masters = std::mem::take(&mut reader.section_masters);
        for (i, name) in masters.iter().enumerate() {
            if let (Some(n), Some(sec)) = (
                name.as_ref().or(default_master.as_ref()),
                reader.sections.get_mut(i),
            ) {
                sec.page_borders = styles.page_borders(n);
                if let Some(x) = styles.page_extra(n) {
                    sec.layout.gutter = x.gutter;
                    sec.text_direction = x.direction;
                    pages.gutter_at_top |= x.gutter_at_top;
                    pages.mirror_margins |= x.mirrored;
                    background = background.or(x.background);
                }
                if let Some(f) = styles.page_format(n) {
                    sec.layout.page_number_format = f;
                }
                if !reader.inline.get(i).copied().unwrap_or(false) {
                    if let Some(c) = styles.page_columns(n) {
                        sec.columns = c;
                    }
                }
            }
            let Some(m) = name
                .as_ref()
                .or(default_master.as_ref())
                .and_then(|n| Styles::master(root, n))
            else {
                continue;
            };
            // §19.402 style:next-style-name: a master page for the first page only, on the same
            // page layout, is the different first page of the section.
            let next = m
                .attr(STYLE, "next-style-name")
                .filter(|n| Some(*n) != m.attr(STYLE, "name"))
                .and_then(|n| Styles::master(root, n))
                .filter(|n| n.attr(STYLE, "page-layout-name") == m.attr(STYLE, "page-layout-name"));
            let (m, first_page) = next.map_or((m, None), |n| (n, Some(m)));
            // §19.475 style:display: a header or footer that is switched off.
            let shown = |m: &Element, tag: &str| {
                m.child(STYLE, tag).is_some_and(|el| {
                    el.attr(STYLE, "display") != Some("false")
                        && el.attr(crate::ns::BO, "absent") != Some("true")
                })
            };
            let mut region = |m: &Element, tag: &str| {
                let el = m
                    .child(STYLE, tag)
                    .or_else(|| m.child(crate::ns::BO, tag))?;
                if !shown(m, tag) && (!tag.contains('-') || el.elements().next().is_none()) {
                    return None;
                }
                // §5.5.2: the changes of a header are its own.
                reader.changes = read_changes(el);
                reader.cells.push(Vec::new());
                reader.block(el, 0);
                reader.cells.pop()
            };
            let mut all = |tag: &str| bo_model::HeaderFooter {
                default: region(m, tag),
                even: region(m, &format!("{tag}-left")),
                first: match first_page {
                    Some(f) => region(f, tag),
                    None => region(m, &format!("{tag}-first")),
                },
            };
            let (headers, footers) = (all("header"), all("footer"));
            even_and_odd |= shown(m, "header-left") || shown(m, "footer-left");
            if let Some(sec) = reader.sections.get_mut(i) {
                sec.title_page =
                    first_page.is_some() || shown(m, "header-first") || shown(m, "footer-first");
                sec.headers = headers;
                sec.footers = footers;
            }
        }
    }
    link_threads(&mut reader.comments, &reader.threads);
    let media = reader.media.into_inner();
    let mut doc = Document {
        media: media.parts,
        numbering: reader.numbering,
        even_and_odd_headers: even_and_odd,
        footnotes: reader.footnotes,
        endnotes: reader.endnotes,
        comments: reader.comments,
        footnote_pr,
        endnote_pr,
        sections: reader.sections,
        styles: styles.sheet.clone(),
        default_run: styles.default_text.clone(),
        default_para: styles.default_para,
        pages,
        design: bo_model::DocDesign {
            background,
            display_background_shape: background.is_some(),
            ..bo_model::DocDesign::default()
        },
        hyphenation: if styles.hyphenation.auto {
            styles.hyphenation
        } else {
            bo_model::Hyphenation::default()
        },
        ..Document::default()
    };
    own_scripts(&mut doc);
    Ok((doc, media.charts.unwrap_or_default()))
}

/// Comments of a thread know each other by the id of their last paragraph (`w14:paraId`,
/// [MS-DOCX] §2.5.4.1 commentEx).
fn link_threads(comments: &mut [bo_model::Comment], names: &[(String, String)]) {
    if !comments.iter().any(|c| c.done) && names.iter().all(|(_, p)| p.is_empty()) {
        return;
    }
    let ids: Vec<String> = (1..=comments.len()).map(|i| format!("{i:08X}")).collect();
    let by_name: HashMap<&str, usize> = names
        .iter()
        .enumerate()
        .filter(|(_, (n, _))| !n.is_empty())
        .map(|(i, (n, _))| (n.as_str(), i))
        .collect();
    for (i, (c, (_, parent))) in comments.iter_mut().zip(names).enumerate() {
        c.para_id = Some(ids[i].clone());
        c.parent_para_id = by_name
            .get(parent.as_str())
            .filter(|p| **p != i)
            .map(|p| ids[*p].clone());
    }
}

/// ODF names the font of every script, most often the same one; the model names the East Asian
/// and complex script fonts only where they are not the Latin one (ECMA-376 Part 1,
/// §17.3.2.26). Drops those of the document that say nothing new.
fn own_scripts(doc: &mut Document) {
    fn settle(r: &mut RunProps, base: &RunProps) {
        let latin = r.font.as_ref().or(base.font.as_ref()).cloned();
        for (own, inherited) in [
            (&mut r.font_east_asia, &base.font_east_asia),
            (&mut r.font_cs, &base.font_cs),
        ] {
            if own.is_some() && *own == latin && inherited.is_none() {
                *own = None;
            }
        }
    }
    fn blocks(blocks: &mut [Block], sheet: &bo_model::StyleSheet, base: &RunProps) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    let id = p.props.style.as_deref().or_else(|| {
                        sheet
                            .default_of(bo_model::StyleKind::Paragraph)
                            .map(|s| s.id.as_str())
                    });
                    let (above, around) =
                        id.map(|id| sheet.resolve_paragraph(id)).unwrap_or_default();
                    let around = around.inherit(base);
                    let rtl = p.props.bidi.or(above.bidi) == Some(true);
                    for r in &mut p.runs {
                        // ODF has no direction of runs: the writing mode of the paragraph
                        // goes for its signs too, which §17.3.2.30 rtl says per run.
                        let sign = |c: &RunContent| matches!(c, RunContent::Text(t) if t.contains(|c: char| !c.is_ascii_alphanumeric()));
                        if rtl && r.content.iter().any(sign) {
                            r.props.rtl = Some(true);
                        }
                        match &r.props.style {
                            Some(id) => {
                                let around = sheet.resolve_character(id).inherit(&around);
                                settle(&mut r.props, &around);
                            }
                            None => settle(&mut r.props, &around),
                        }
                        for c in &mut r.content {
                            if let RunContent::Image(i) = c {
                                if let Some(t) = i.shape.as_mut().and_then(|s| s.text.as_mut()) {
                                    blocks_of(t, sheet, base);
                                }
                            }
                        }
                    }
                }
                Block::Table(t) => {
                    for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                        blocks_of(&mut c.blocks, sheet, base);
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    use blocks as blocks_of;
    settle(&mut doc.default_run, &RunProps::default());
    // Styles from the root of each chain down: a style's own base is settled before it.
    let depth: Vec<usize> = doc
        .styles
        .styles
        .iter()
        .map(|s| doc.styles.chain(&s.id).len())
        .collect();
    let mut order: Vec<usize> = (0..depth.len()).collect();
    order.sort_by_key(|i| depth[*i]);
    for i in order {
        let base = match doc.styles.styles[i].based_on.clone() {
            Some(id) => doc.styles.resolve_paragraph(&id).1,
            None => RunProps::default(),
        }
        .inherit(&doc.default_run);
        settle(&mut doc.styles.styles[i].rpr, &base);
    }
    let (sheet, base) = (&doc.styles, &doc.default_run);
    for s in &mut doc.sections {
        blocks(&mut s.blocks, sheet, base);
        for h in [&mut s.headers, &mut s.footers] {
            for b in [&mut h.default, &mut h.first, &mut h.even]
                .into_iter()
                .flatten()
            {
                blocks(b, sheet, base);
            }
        }
    }
    for b in doc.footnotes.values_mut().chain(doc.endnotes.values_mut()) {
        blocks(b, sheet, base);
    }
    for c in &mut doc.comments {
        blocks(&mut c.blocks, sheet, base);
    }
    for l in doc
        .numbering
        .abstracts
        .iter_mut()
        .flat_map(|a| &mut a.levels)
    {
        settle(&mut l.rpr, base);
    }
}

/// A positive count attribute of the table namespace (1 when absent or invalid).
fn attr_count(e: &Element, name: &str) -> usize {
    e.attr(TABLE, name)
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(1)
}

/// `table:number-*-repeated` (§19.675, §19.677), capped.
fn repeat(e: &Element, name: &str) -> usize {
    attr_count(e, name).min(MAX_TABLE_CELLS)
}
