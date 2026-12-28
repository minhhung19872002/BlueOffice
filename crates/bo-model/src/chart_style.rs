//! Chart formatting shared by BlueSheet, BlueSlide and BlueDoc charts (CORE-CHART-007).
//!
//! The formatting is what a DrawingML chart part stores as shape properties (`c:spPr`,
//! ECMA-376 Part 1, §21.2.2.197 → §20.1.2.2.35 CT_ShapeProperties) and text properties
//! (`c:txPr`, §21.2.2.216) on the chart space, plot area, axes, gridlines and series, plus the
//! data labels (§21.2.2.49 dLbls) and gridline switches of a quick layout. Writers emit these
//! elements directly; readers recover them from the same elements, so a formatted chart
//! survives a save / open cycle in every format.

use crate::sheet::ChartColor;
use serde::{Deserialize, Serialize};

/// How the series of filled plots (bars, areas, pies, bubbles) are painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SeriesFill {
    /// §20.1.8.54 solidFill of the series colour.
    #[default]
    Solid,
    /// §20.1.8.33 gradFill: a lighter tint of the series colour to the colour itself.
    Gradient,
    /// solidFill with §20.1.2.3.1 alpha (translucent).
    Soft,
    /// §20.1.8.44 noFill with an outline in the series colour.
    Outline,
}

/// §21.2.2.49 dLbls: what the data labels show (§21.2.2.189 showVal, §21.2.2.187 showPercent,
/// §21.2.2.184 showCatName, §21.2.2.188 showSerName) and §21.2.2.48 dLblPos.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DataLabels {
    /// Show the value.
    pub value: bool,
    /// Show the percentage (pies).
    pub percent: bool,
    /// Show the category name.
    pub category: bool,
    /// Show the series name.
    pub series: bool,
    /// §21.2.2.48 ST_DLblPos (`outEnd`, `inEnd`, `ctr`, `bestFit`, `t`, …); `None` = default.
    pub pos: Option<String>,
    /// `c:showLeaderLines`: lines from the labels of a pie to their slices; `None` = on for pies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader_lines: Option<bool>,
    /// `c:numFmt@formatCode` of the values (not linked to the source).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_fmt: Option<String>,
    /// `c:separator` between the parts of a label; `None` = `", "`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    /// Text colour (`c:txPr`); `None` = that of the chart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ChartColor>,
}

impl DataLabels {
    /// Shows anything at all.
    #[must_use]
    pub fn any(&self) -> bool {
        self.value || self.percent || self.category || self.series
    }
}

/// The fill of a shape or a line in a chart style part ([MS-ODRAWXML] 2.24 cs:spPr). The colour named
/// `phClr` is that of the element itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum StyleFill {
    /// No fill.
    #[default]
    None,
    /// §20.1.8.54 solidFill.
    Solid(ChartColor),
    /// §20.1.8.33 gradFill: the stops (thousandths of a percent) and the angle of §20.1.8.41 lin in
    /// 60 000ths of a degree, `None` for a circle (§20.1.8.46 path).
    Gradient(Vec<(u32, ChartColor)>, Option<i32>),
    /// §20.1.8.47 pattFill: the preset, its foreground and its background.
    Pattern(String, ChartColor, ChartColor),
}

/// The look of one element in a chart style part ([MS-ODRAWXML] 2.24 CT_StyleEntry).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleEntry {
    /// Its fill.
    pub fill: StyleFill,
    /// Its line and the width in EMU; `None` = no line.
    pub line: Option<(StyleFill, u32)>,
    /// Text colour (cs:fontRef); `None` = black.
    pub color: Option<ChartColor>,
    /// Text size in hundredths of a point; 0 = 1000.
    pub size: u32,
    /// Bold text.
    pub bold: bool,
    /// Capital letters (§20.1.10.64 ST_TextCapsType `all`).
    pub caps: bool,
    /// Space between the letters in hundredths of a point.
    pub spacing: i32,
    /// The body of the text has insets of its own (cs:bodyPr).
    pub inset: bool,
}

/// What the style part beside an extended chart says ([MS-ODRAWXML] 2.24 cs:chartStyle): the chart
/// names none of it, the reference applications draw it from here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartStyle {
    /// cs:chartArea.
    pub area: StyleEntry,
    /// cs:chartArea@mods `allowNoFillOverride` and `allowNoLineOverride`: an application may leave out
    /// the fill, the line. On slides they are (measured), on sheets not.
    pub area_optional: (bool, bool),
    /// cs:dataPoint.
    pub point: StyleEntry,
    /// cs:dataPointLine.
    pub point_line: StyleEntry,
    /// cs:title.
    pub title: StyleEntry,
    /// cs:axisTitle.
    pub axis_title: StyleEntry,
    /// cs:categoryAxis.
    pub category: StyleEntry,
    /// cs:valueAxis.
    pub value: StyleEntry,
    /// cs:gridlineMajor.
    pub grid: StyleEntry,
    /// cs:seriesLine.
    pub series_line: StyleEntry,
    /// cs:legend.
    pub legend: StyleEntry,
    /// cs:dataLabel.
    pub label: StyleEntry,
}

/// Switches of an extended chart ([MS-ODRAWXML] 2.24 cx:layoutPr). Every field defaults to what a new
/// chart has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExSwitches {
    /// cx:visibility@connectorLines is off (waterfall).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_connectors: bool,
    /// cx:visibility@meanMarker is off (box and whisker).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_mean: bool,
    /// cx:visibility@nonoutliers (box and whisker): the values between the ends of the whiskers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub points: bool,
    /// cx:visibility@meanLine (box and whisker).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mean_line: bool,
    /// cx:parentLabelLayout `banner`: the groups of a treemap are named in a band above them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub banner: bool,
}

/// Formatting of a chart (style, colours and the parts of a quick layout that are not titles or
/// the legend). Every field defaults to "as the application draws it".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChartFormat {
    /// Series colours in order (cycled); used for series without their own fill. Empty = the
    /// host's default colours.
    pub palette: Vec<ChartColor>,
    /// Series fill treatment.
    pub series_fill: SeriesFill,
    /// Series outline colour (§20.1.2.2.24 ln on the series spPr); `None` = no outline.
    pub outline: Option<ChartColor>,
    /// Series outline width in EMU (§20.1.2.2.24 `ln@w`); 0 = 9525 (0.75 pt).
    pub outline_w: u32,
    /// Line width of line / scatter / radar series in EMU; `None` = 28575 (2.25 pt).
    pub line_w: Option<u32>,
    /// Markers on line series (§21.2.2.106 marker / §21.2.2.174 symbol `circle`).
    pub markers: bool,
    /// Outer shadow on the series (§20.1.8.49 outerShdw in §20.1.8.25 effectLst).
    pub shadow: bool,
    /// §21.2.2.75 gapWidth of bar groups (percent); `None` = 150.
    pub gap_width: Option<u32>,
    /// Chart area fill (`c:chartSpace/c:spPr`, §21.2.2.29); `None` = white / page.
    pub chart_fill: Option<ChartColor>,
    /// Chart area border; `None` = automatic (grey in documents and on sheets, none on slides).
    pub chart_line: Option<ChartColor>,
    /// The chart area says it has no fill / no border (`a:noFill`, §20.1.8.44).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chart_no_fill: bool,
    /// See [`Self::chart_no_fill`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chart_no_line: bool,
    /// Shadow around the chart area (§20.1.8.49 outerShdw of `c:chartSpace/c:spPr`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chart_shadow: bool,
    /// Dash of the border, effects and bevel of the chart area.
    #[serde(skip_serializing_if = "crate::chart_fx::ChartPartLook::is_plain")]
    pub area_look: crate::chart_fx::ChartPartLook,
    /// Effects and bevel of the plot area.
    #[serde(skip_serializing_if = "crate::chart_fx::ChartPartLook::is_plain")]
    pub plot_look: crate::chart_fx::ChartPartLook,
    /// Dash of the gridlines.
    #[serde(skip_serializing_if = "crate::chart_fx::ChartPartLook::is_plain")]
    pub grid_look: crate::chart_fx::ChartPartLook,
    /// Plot area fill (`c:plotArea/c:spPr`, §21.2.2.145).
    pub plot_fill: Option<ChartColor>,
    /// The file says nothing about the plot area: automatic, white over a filled chart area in
    /// documents and on sheets. Without it, no `plot_fill` is no fill.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub plot_auto: bool,
    /// Gridline colour (`c:majorGridlines/c:spPr/a:ln`, §21.2.2.100).
    pub grid_color: Option<ChartColor>,
    /// Gridline width in EMU; `None` = 9525.
    pub grid_w: Option<u32>,
    /// Axis line colour (`c:catAx/c:spPr/a:ln`).
    pub axis_line: Option<ChartColor>,
    /// Text colour of the chart (`c:chartSpace/c:txPr` §21.2.2.216, `a:defRPr` solidFill).
    pub text_color: Option<ChartColor>,
    /// Outline of the chart's letters (`a:defRPr/a:ln`, §20.1.2.2.24).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_line: Option<ChartColor>,
    /// Shadow behind the chart's letters (`a:defRPr/a:effectLst`, §20.1.8.49 outerShdw).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_shadow: bool,
    /// Base font size in hundredths of a point (`a:defRPr@sz`); `None` = automatic.
    pub font_size: Option<u32>,
    /// Typeface of the chart's text (`a:defRPr/a:latin@typeface`, §21.1.2.3.7); `None` = the
    /// theme's body font.
    pub font_face: Option<String>,
    /// Bold chart title (`a:defRPr@b` of the title's text).
    pub title_bold: bool,
    /// Size of the chart title's text in hundredths of a point (`a:rPr@sz` / `a:defRPr@sz` of
    /// the title, §21.2.2.210); `None` = automatic.
    pub title_size: Option<u32>,
    /// The title is rich text that names no typeface and has no default run properties
    /// (§21.1.2.3.2 defRPr): it takes nothing from the chart and is black Arial. `None`: it is
    /// where the chart's text has no look of its own, as such titles are written
    /// ([`ChartFormat::has_text_look`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_plain: Option<bool>,
    /// The chart part formats none of its chart area, plot area, axes and gridlines
    /// (no `c:spPr` on them, §21.2.2.197): the reference draws such a chart with its automatic
    /// ("classic") formatting — black text, gridlines and axis lines, a grey chart border.
    /// Read from files only (not serialised).
    #[serde(skip)]
    pub classic: bool,
    /// The part names its style as the current applications do (`c14:style` of [MS-ODRAWXML] beside
    /// §21.2.2.203 style): automatic gridlines and axis lines are then a tint of the text colour,
    /// and an automatic title is larger.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tinted: bool,
    /// §21.2.2.203 style (1 – 48), of `c14:style` less 100; `None` = 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<u8>,
    /// The file has series (or points of a pie) without a look of their own: what has no colour
    /// stays automatic when the chart is written. Read from files only (not serialised).
    #[serde(skip)]
    pub auto_series: bool,
    /// §21.2.2.156 roundedCorners of the chart area.
    pub rounded: bool,
    /// The value axis has no major gridlines (§21.2.2.100 majorGridlines absent).
    pub hide_val_grid: bool,
    /// The category axis has major gridlines.
    pub cat_grid: bool,
    /// Data labels of every series; `None` = no labels.
    pub data_labels: Option<DataLabels>,
    /// The line around the parts of an extended chart as its series or its style part
    /// ([MS-ODRAWXML] 2.24 cs:dataPoint) says: the colour (`phClr` = that of the part itself; `None` =
    /// no line) and the width in EMU. `None`: neither is known. Read from files only.
    #[serde(skip)]
    pub part_line: Option<(Option<ChartColor>, u32)>,
    /// The style part of an extended chart. Read from files only.
    #[serde(skip)]
    pub part_style: Option<Box<PartStyle>>,
    /// Switches of an extended chart.
    #[serde(skip_serializing_if = "is_plain")]
    pub ex: ExSwitches,
}

// serde hands the field over by reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_plain(ex: &ExSwitches) -> bool {
    *ex == ExSwitches::default()
}

impl ChartFormat {
    /// Whether the chart's text has a look of its own beside its size.
    #[must_use]
    pub fn has_text_look(&self) -> bool {
        self.text_color.is_some()
            || self.font_face.is_some()
            || self.text_line.is_some()
            || self.text_shadow
    }

    /// None of the chart area, plot area, axes and gridlines has a look of its own; that the plot
    /// area has no fill is none.
    #[must_use]
    pub fn unformatted(&self) -> bool {
        self.classic
            || (self.chart_fill.is_none()
                && self.chart_line.is_none()
                && !self.chart_no_fill
                && !self.chart_no_line
                && self.plot_fill.is_none()
                && self.grid_color.is_none()
                && self.axis_line.is_none())
    }

    /// Nothing differs from the defaults.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == ChartFormat::default()
    }
}
