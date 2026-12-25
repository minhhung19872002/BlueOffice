//! What the looks of `.xls` and `.xlsb` cells have in common: the numbers both formats use for
//! patterns, lines, alignments and colours, as the words of the BlueSheet model.

use bo_model::sheet::{
    BorderEdge, CellAlignment, CellProtection, Dxf, Fill, GradientFill, Pane, PaneState,
    PatternFill, SheetColor, SheetView, TextRun,
};

/// Rows and columns of a sheet.
pub(crate) const MAX_ROWS: u32 = 1_048_576;
pub(crate) const MAX_COLS: u32 = 16_384;

/// [MS-XLS] FillPattern, [MS-XLSB] BrtFill `fls`.
const PATTERNS: [&str; 19] = [
    "none",
    "solid",
    "mediumGray",
    "darkGray",
    "lightGray",
    "darkHorizontal",
    "darkVertical",
    "darkDown",
    "darkUp",
    "darkGrid",
    "darkTrellis",
    "lightHorizontal",
    "lightVertical",
    "lightDown",
    "lightUp",
    "lightGrid",
    "lightTrellis",
    "gray125",
    "gray0625",
];

/// [MS-XLS] BorderStyle.
const LINES: [&str; 14] = [
    "none",
    "thin",
    "medium",
    "dashed",
    "dotted",
    "thick",
    "double",
    "hair",
    "mediumDashed",
    "dashDot",
    "mediumDashDot",
    "dashDotDot",
    "mediumDashDotDot",
    "slantDashDot",
];

/// [MS-XLS] HorizAlign.
const HORIZONTAL: [&str; 8] = [
    "general",
    "left",
    "center",
    "right",
    "fill",
    "justify",
    "centerContinuous",
    "distributed",
];

/// [MS-XLS] VertAlign.
const VERTICAL: [&str; 5] = ["top", "center", "bottom", "justify", "distributed"];

/// The place of `value` in `list`, added when it is new.
pub(crate) fn intern<T: PartialEq>(list: &mut Vec<T>, value: T) -> u32 {
    let at = list.iter().position(|x| *x == value).unwrap_or_else(|| {
        list.push(value);
        list.len() - 1
    });
    u32::try_from(at).unwrap_or(0)
}

/// The fills every stylesheet begins with (ECMA-376 Part 1, §18.8.21).
pub(crate) fn first_fills() -> Vec<Fill> {
    ["none", "gray125"]
        .map(|p| {
            Fill::Pattern(PatternFill {
                pattern: Some(p.into()),
                ..PatternFill::default()
            })
        })
        .to_vec()
}

/// Name of a pattern.
pub(crate) fn pattern_name(fls: u32) -> Option<String> {
    PATTERNS.get(fls as usize).map(|p| (*p).to_owned())
}

pub(crate) fn pattern_fill(fls: u32, fg: Option<SheetColor>, bg: Option<SheetColor>) -> Fill {
    let name = PATTERNS.get(fls as usize).copied().unwrap_or("none");
    let painted = name != "none";
    Fill::Pattern(PatternFill {
        pattern: Some(name.into()),
        fg: fg.filter(|c| painted && c.indexed != Some(64)),
        bg: bg.filter(|c| painted && c.indexed != Some(65)),
    })
}

/// A gradient: its kind (0 linear, 1 from a rectangle), angle, and the rectangle as left, right,
/// top, bottom.
pub(crate) fn gradient_fill(
    kind: u32,
    degree: f64,
    sides: [f64; 4],
    stops: Vec<(f64, SheetColor)>,
) -> Fill {
    let path = kind == 1;
    let side = |v: f64| Some(v).filter(|v| path && v.is_finite() && *v != 0.0);
    Fill::Gradient(GradientFill {
        kind: path.then(|| "path".into()),
        degree: Some(degree).filter(|d| !path && d.is_finite() && *d != 0.0),
        left: side(sides[0]),
        right: side(sides[1]),
        top: side(sides[2]),
        bottom: side(sides[3]),
        stops,
    })
}

pub(crate) fn edge(style: u32, color: Option<SheetColor>) -> BorderEdge {
    match LINES.get(style as usize) {
        None | Some(&"none") => BorderEdge::default(),
        Some(name) => BorderEdge {
            style: Some((*name).into()),
            // Number 64 is the colour of text of the system, the one of a line without a colour.
            color: Some(
                color
                    .filter(|c| c.indexed != Some(64))
                    .unwrap_or(SheetColor {
                        auto: true,
                        ..SheetColor::default()
                    }),
            ),
        },
    }
}

/// The alignment fields both formats have.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Align {
    pub horizontal: u32,
    pub vertical: u32,
    pub wrap: bool,
    pub justify_last: bool,
    pub shrink: bool,
    pub indent: u32,
    pub rotation: u32,
    pub reading_order: u32,
}

impl Align {
    /// `None` when everything is as in a new workbook.
    pub fn build(self) -> Option<CellAlignment> {
        let word = |list: &[&str], i: u32, usual: u32| {
            (i != usual)
                .then(|| list.get(i as usize).map(|w| (*w).to_owned()))
                .flatten()
        };
        let some = |v: u32| (v != 0).then_some(v);
        let a = CellAlignment {
            horizontal: word(&HORIZONTAL, self.horizontal, 0),
            vertical: word(&VERTICAL, self.vertical, 2),
            wrap_text: self.wrap,
            shrink_to_fit: self.shrink,
            indent: some(self.indent),
            text_rotation: some(self.rotation).filter(|r| *r <= 180 || *r == 255),
            reading_order: some(self.reading_order),
            justify_last_line: self.justify_last,
            relative_indent: None,
        };
        (a != CellAlignment::default()).then_some(a)
    }
}

pub(crate) fn protection(locked: bool, hidden: bool) -> Option<CellProtection> {
    (!locked || hidden).then(|| CellProtection {
        locked: (!locked).then_some(false),
        hidden: hidden.then_some(true),
    })
}

/// [MS-XLS] §2.4.122 Font `uls`.
pub(crate) fn underline(uls: u8) -> Option<String> {
    let kind = match uls {
        0x01 => "single",
        0x02 => "double",
        0x21 => "singleAccounting",
        0x22 => "doubleAccounting",
        _ => return None,
    };
    Some(kind.into())
}

/// [MS-XLS] §2.4.122 Font `sss`.
pub(crate) fn vertical_position(sss: u16) -> Option<String> {
    match sss {
        1 => Some("superscript".into()),
        2 => Some("subscript".into()),
        _ => None,
    }
}

pub(crate) fn font_scheme(v: u8) -> Option<String> {
    match v {
        1 => Some("major".into()),
        2 => Some("minor".into()),
        _ => None,
    }
}

/// `nTintShade` as `tint`.
pub(crate) fn tint(v: i16) -> Option<f64> {
    (v != 0).then(|| f64::from(v) / 32_767.0)
}

pub(crate) fn rgb(r: u8, g: u8, b: u8) -> SheetColor {
    SheetColor::rgb(&format!("{r:02X}{g:02X}{b:02X}"))
}

/// Most cells without a value taken from a workbook: they only carry a format.
pub(crate) const MAX_BLANKS: usize = 2_000_000;

/// Most pieces of formatted text in the cells of a workbook; the rest is plain.
pub(crate) const MAX_RUNS: usize = 500_000;

/// A shared string: its text, and where another font begins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SharedText {
    pub text: String,
    /// UTF-16 position and font number.
    pub cuts: Vec<(u16, u16)>,
}

impl SharedText {
    /// Its pieces, taken off `budget`.
    pub fn runs<'a>(
        &self,
        budget: &mut usize,
        font: impl Fn(u16) -> Option<&'a bo_model::sheet::Font>,
    ) -> Vec<TextRun> {
        if self.cuts.is_empty() || self.cuts.len() >= *budget {
            return Vec::new();
        }
        *budget -= self.cuts.len() + 1;
        cut_runs(
            &self.text,
            (self.cuts.iter()).map(|(at, ifnt)| (usize::from(*at), font(*ifnt).cloned())),
        )
    }
}

/// The colour `c`, of the workbook's own palette (numbers 8 to 63) when it has one.
pub(crate) fn from_palette(c: SheetColor, palette: &[SheetColor]) -> SheetColor {
    let own = (c.indexed)
        .and_then(|i| i.checked_sub(8))
        .and_then(|i| palette.get(i as usize));
    match own {
        Some(own) => SheetColor {
            tint: c.tint,
            ..own.clone()
        },
        None => c,
    }
}

/// [`from_palette`] for every colour of a format of rules.
pub(crate) fn palette_in_dxf(dxf: &mut Dxf, palette: &[SheetColor]) {
    if palette.is_empty() {
        return;
    }
    let mut colors: Vec<&mut SheetColor> = Vec::new();
    colors.extend(dxf.font.as_mut().and_then(|f| f.color.as_mut()));
    match &mut dxf.fill {
        Some(Fill::Pattern(p)) => colors.extend(p.fg.as_mut().into_iter().chain(p.bg.as_mut())),
        Some(Fill::Gradient(g)) => colors.extend(g.stops.iter_mut().map(|s| &mut s.1)),
        None => {}
    }
    if let Some(b) = &mut dxf.border {
        let sides = [&mut b.left, &mut b.right, &mut b.top, &mut b.bottom];
        colors.extend(sides.into_iter().filter_map(|e| e.color.as_mut()));
    }
    for c in colors {
        *c = from_palette(std::mem::take(c), palette);
    }
}

/// `text` cut where another font begins: UTF-16 positions in order and their fonts. Empty when
/// it is all of one look.
pub(crate) fn cut_runs(
    text: &str,
    cuts: impl Iterator<Item = (usize, Option<bo_model::sheet::Font>)>,
) -> Vec<TextRun> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut pieces = vec![(0, None)];
    for (from, font) in cuts {
        if from >= units.len() || from < pieces.last().map_or(0, |p| p.0) {
            break;
        }
        pieces.push((from, font));
    }
    if pieces.len() == 1 {
        return Vec::new();
    }
    let ends: Vec<usize> = (pieces.iter().skip(1).map(|p| p.0))
        .chain([units.len()])
        .collect();
    (pieces.into_iter().zip(ends))
        .filter(|((from, _), to)| from < to)
        .map(|((from, font), to)| TextRun {
            text: String::from_utf16_lossy(&units[from..to]),
            font,
        })
        .collect()
}

/// Height of a row in points; `None` outside what a row can have.
pub(crate) fn twips(v: u16) -> Option<f64> {
    let pt = f64::from(v) / 20.0;
    (pt <= 409.5).then_some(pt)
}

/// A1 reference of a cell, `None` for A1 itself.
pub(crate) fn corner(row: u32, col: u32) -> Option<String> {
    let inside = row < MAX_ROWS && col < MAX_COLS && (row, col) != (0, 0);
    inside.then(|| bo_model::sheet::CellRef::new(row, col).to_string())
}

/// [MS-XLS] PaneType.
pub(crate) fn pane_name(pnn: u32) -> &'static str {
    match pnn {
        0 => "bottomRight",
        1 => "topRight",
        2 => "bottomLeft",
        _ => "topLeft",
    }
}

/// The pane of a view; `None` when nothing is split.
pub(crate) fn pane(
    (x, y): (f64, f64),
    (row, col): (u32, u32),
    active: u32,
    state: PaneState,
) -> Option<Pane> {
    let sane = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
    let (x, y) = (sane(x), sane(y));
    (x > 0.0 || y > 0.0).then(|| Pane {
        x_split: x,
        y_split: y,
        top_left_cell: corner(row, col),
        active_pane: Some(pane_name(active).into()),
        state,
    })
}

/// A `selection` of a view (§18.3.1.78).
pub(crate) fn select(view: &mut SheetView, pnn: u32, (row, col): (u32, u32), sqref: &str) {
    if view.selections.len() >= 4 || row >= MAX_ROWS || col >= MAX_COLS {
        return;
    }
    let mut attrs = Vec::new();
    if pnn < 3 {
        attrs.push(("pane".to_owned(), pane_name(pnn).to_owned()));
    }
    let cell = bo_model::sheet::CellRef::new(row, col).to_string();
    attrs.push(("activeCell".to_owned(), cell.clone()));
    let sqref = if sqref.is_empty() { &cell } else { sqref };
    attrs.push(("sqref".to_owned(), sqref.to_owned()));
    view.selections.push(attrs);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_numbers_are_the_usual_look() {
        assert_eq!(pattern_fill(99, None, None), first_fills()[0]);
        assert_eq!(edge(77, None), BorderEdge::default());
        let odd = Align {
            horizontal: 55,
            vertical: 9,
            rotation: 200,
            ..Align::default()
        };
        assert_eq!(odd.build(), None);
        assert_eq!(corner(MAX_ROWS, 0), None);
        assert_eq!(pane((f64::NAN, -1.0), (0, 0), 0, PaneState::Frozen), None);
    }
}
