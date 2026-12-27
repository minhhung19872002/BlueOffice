//! `.ods` spreadsheet cells (ODF 1.3 Part 3, §9.1 Tables, §19.385 office:value-type).

use crate::dom::{self, escape, Element, Node};
use crate::ns::{DRAW, FO, OFFICE, STYLE, SVG, TABLE, TEXT, XLINK};
use crate::odt_write::XMLNS;
use crate::package::{meta_xml, OdfPackage};
use crate::{OdfError, Result, MIME_ODS};

/// Maximum rows / columns addressed (ODF has no hard limit; these match
/// common spreadsheet applications and keep repeat counts sane).
pub const MAX_ROWS: u32 = 1 << 20;
pub const MAX_COLS: u32 = 1 << 14;
/// Maximum number of value cells produced by expanding repeated cells/rows.
const MAX_CELLS: usize = 2_000_000;

/// A whole spreadsheet (intermediate type; mapping to the sheet model is done
/// by the BlueSheet integration layer).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpreadsheetDoc {
    /// Sheets in document order.
    pub sheets: Vec<Sheet>,
    /// Automatic cell styles (`style:style` of family `table-cell`, §16.2).
    pub styles: Vec<CellStyle>,
    /// Automatic text styles (family `text`) that [`TextSpan`]s name.
    pub text_styles: Vec<TextStyle>,
    /// Other files of the package (pictures): path, bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// Data styles (§16.29) the cell styles name, as format codes.
    pub number_styles: Vec<NumberStyle>,
    /// Named ranges and expressions (§9.4.11 `table:named-expressions`).
    pub names: Vec<NamedExpression>,
    /// Data validation rules (§9.4.4 `table:content-validations`).
    pub validations: Vec<crate::ContentValidation>,
    /// `table:structure-protected` on `office:spreadsheet`: sheets cannot be added, removed,
    /// renamed or moved.
    pub structure_protection: Option<Protection>,
    /// Common cell styles (styles.xml `office:styles`), e.g. the styles `style:map` applies.
    pub common_styles: Vec<CellStyle>,
    /// Database ranges (§9.4.14 `table:database-ranges`), e.g. ranges with filter buttons.
    pub database_ranges: Vec<DatabaseRange>,
    /// DataPilot (pivot) tables (§9.6.2 `table:data-pilot-tables`).
    pub data_pilots: Vec<crate::ods_pivot::DataPilotTable>,
}

/// §9.4.15 `table:database-range`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DatabaseRange {
    /// `table:name`.
    pub name: String,
    /// `table:target-range-address` (§18.3.5 cellRangeAddress, e.g. `'Sheet1'.A1:'Sheet1'.C9`).
    pub target: String,
    /// `table:display-filter-buttons`: the header row shows AutoFilter buttons.
    pub filter_buttons: bool,
    /// §9.5.2 `table:filter`: groups joined by AND, conditions in a group joined by OR.
    pub filter: Vec<Vec<FilterCondition>>,
    /// §9.5.8 `table:sort-by` keys, most significant first: (0-based column, descending).
    pub sort: Vec<(u32, bool)>,
    /// §9.5.7 `table:case-sensitive` of the sort.
    pub sort_case_sensitive: bool,
    /// §19.618 `table:contains-header="false"`: the first row is data, not column labels.
    pub without_header: bool,
    /// A row of totals follows the range (own attribute: ODF ranges end with their data).
    pub totals_row: bool,
}

/// §9.5.5 `table:filter-condition`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilterCondition {
    /// `table:field-number`: 0-based column inside the range.
    pub field: u32,
    /// `table:operator` (§19.680): `=`, `!=`, `<`, `begins-with`, `top values`, `empty`, …
    pub operator: String,
    /// `table:value`.
    pub value: String,
    /// `table:data-type="number"`.
    pub numeric: bool,
    /// §9.5.6 `table:filter-set-item` values: the cell equals any of them.
    pub set: Vec<String>,
}

fn write_condition(out: &mut String, c: &FilterCondition) {
    out.push_str(&format!(
        r#"<table:filter-condition table:field-number="{}" table:value="{}" table:operator="{}" table:data-type="{}""#,
        c.field,
        escape(&c.value),
        escape(&c.operator),
        if c.numeric { "number" } else { "text" }
    ));
    if c.set.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for v in &c.set {
        out.push_str(&format!(
            r#"<table:filter-set-item table:value="{}"/>"#,
            escape(v)
        ));
    }
    out.push_str("</table:filter-condition>");
}

fn write_or(out: &mut String, group: &[FilterCondition]) {
    if let [one] = group {
        write_condition(out, one);
        return;
    }
    out.push_str("<table:filter-or>");
    for c in group {
        write_condition(out, c);
    }
    out.push_str("</table:filter-or>");
}

/// §9.5.2 `table:filter` of the AND of OR groups.
fn write_filter(out: &mut String, groups: &[Vec<FilterCondition>]) {
    let groups: Vec<&Vec<FilterCondition>> = groups.iter().filter(|g| !g.is_empty()).collect();
    if groups.is_empty() {
        return;
    }
    out.push_str("<table:filter>");
    if let [one] = groups.as_slice() {
        write_or(out, one);
    } else {
        out.push_str("<table:filter-and>");
        for g in groups {
            write_or(out, g);
        }
        out.push_str("</table:filter-and>");
    }
    out.push_str("</table:filter>");
}

fn read_condition(e: &Element) -> Option<FilterCondition> {
    Some(FilterCondition {
        field: e.attr(TABLE, "field-number")?.trim().parse().ok()?,
        operator: e.attr(TABLE, "operator")?.trim().to_owned(),
        value: e.attr(TABLE, "value").unwrap_or_default().to_owned(),
        numeric: e.attr(TABLE, "data-type") == Some("number"),
        set: e
            .children_named(TABLE, "filter-set-item")
            .filter_map(|i| i.attr(TABLE, "value"))
            .take(10_000)
            .map(str::to_owned)
            .collect(),
    })
}

/// The conditions directly under `e` (a nested AND inside an OR is flattened).
fn read_or(e: &Element) -> Vec<FilterCondition> {
    if e.is(TABLE, "filter-condition") {
        return read_condition(e).into_iter().collect();
    }
    e.elements()
        .filter(|c| c.is(TABLE, "filter-condition"))
        .filter_map(read_condition)
        .take(1000)
        .collect()
}

fn read_filter(range: &Element) -> Vec<Vec<FilterCondition>> {
    let Some(f) = range.child(TABLE, "filter") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in f.elements() {
        if e.is(TABLE, "filter-and") {
            for c in e.elements().take(1000) {
                out.push(read_or(c));
            }
        } else {
            out.push(read_or(e));
        }
    }
    out.retain(|g| !g.is_empty());
    out
}

/// §9.4.14 `table:database-ranges`.
fn write_database_ranges(out: &mut String, ranges: &[DatabaseRange]) {
    if ranges.is_empty() {
        return;
    }
    out.push_str("<table:database-ranges>");
    for r in ranges {
        out.push_str(&format!(
            r#"<table:database-range table:name="{}" table:target-range-address="{}""#,
            escape(&r.name),
            escape(&r.target)
        ));
        if r.filter_buttons {
            out.push_str(r#" table:display-filter-buttons="true""#);
        }
        if r.without_header {
            out.push_str(r#" table:contains-header="false""#);
        }
        if r.totals_row {
            out.push_str(r#" bo:totals-row="true""#);
        }
        out.push('>');
        write_filter(out, &r.filter);
        if !r.sort.is_empty() {
            out.push_str(&format!(
                r#"<table:sort table:case-sensitive="{}">"#,
                r.sort_case_sensitive
            ));
            for (field, desc) in &r.sort {
                out.push_str(&format!(
                    r#"<table:sort-by table:field-number="{field}" table:data-type="automatic" table:order="{}"/>"#,
                    if *desc { "descending" } else { "ascending" }
                ));
            }
            out.push_str("</table:sort>");
        }
        out.push_str("</table:database-range>");
    }
    out.push_str("</table:database-ranges>");
}

/// A name: §9.4.13 `table:named-expression` (written) or §9.4.12 `table:named-range` (read).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NamedExpression {
    /// `table:name`.
    pub name: String,
    /// The expression in OpenFormula, `of:=…` (a range as `of:=[$Sheet1.$A$1:.$B$5]`).
    pub expression: String,
    /// Index of the sheet the name belongs to; `None` = the whole document.
    pub sheet: Option<usize>,
}

/// §9.4.11 `table:named-expressions` of `names`.
fn write_names<'a>(out: &mut String, names: impl Iterator<Item = &'a NamedExpression>) {
    let mut any = false;
    for n in names {
        if !any {
            out.push_str("<table:named-expressions>");
            any = true;
        }
        out.push_str(&format!(
            r#"<table:named-expression table:name="{}" table:expression="{}"/>"#,
            escape(&n.name),
            escape(&n.expression)
        ));
    }
    if any {
        out.push_str("</table:named-expressions>");
    }
}

/// The names of a `table:named-expressions` element.
fn read_names(el: &Element, sheet: Option<usize>, out: &mut Vec<NamedExpression>) {
    for list in el.children_named(TABLE, "named-expressions") {
        for e in list.elements() {
            let Some(name) = e.attr(TABLE, "name") else {
                continue;
            };
            let expression = if e.is(TABLE, "named-range") {
                match e.attr(TABLE, "cell-range-address") {
                    Some(a) => format!("of:=[{}]", a.trim()),
                    None => continue,
                }
            } else if e.is(TABLE, "named-expression") {
                match e.attr(TABLE, "expression") {
                    Some(x) => x.to_owned(),
                    None => continue,
                }
            } else {
                continue;
            };
            if out.len() < 100_000 {
                out.push(NamedExpression {
                    name: name.to_owned(),
                    expression,
                    sheet,
                });
            }
        }
    }
}

/// A data style: `number:number-style`, `percentage-style`, `date-style`, `time-style` or
/// `text-style` (ODF 1.3 Part 3, §16.29), held as an ECMA-376 §18.8.31 format code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NumberStyle {
    /// `style:name`.
    pub name: String,
    /// The format code (first section only), e.g. `#,##0.00` or `dd/mm/yyyy`.
    pub code: String,
}

/// Formatting of a cell style: §20.183 `fo:font-weight`, §20.181
/// `fo:font-style`, §20.380 `style:text-underline-style`, §20.179
/// `fo:font-size`, §20.174 `fo:color`, §20.175 `fo:font-family`,
/// §20.175 `fo:background-color` (table-cell properties), §20.216
/// `fo:text-align`, §20.396 `fo:wrap-option`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellStyle {
    /// `style:name` of the automatic style.
    pub name: String,
    /// Bold (`fo:font-weight="bold"`).
    pub bold: bool,
    /// Italic (`fo:font-style="italic"`).
    pub italic: bool,
    /// Underlined (`style:text-underline-style` other than `none`).
    pub underline: bool,
    /// Font family name.
    pub font: Option<String>,
    /// Points.
    pub size: Option<f64>,
    /// `RRGGBB`.
    pub color: Option<String>,
    /// `RRGGBB`.
    pub background: Option<String>,
    /// A pattern or gradient, with `background` as its nearest single colour.
    pub fill: Option<crate::ods_extra::CellFill>,
    /// `start`, `center`, `end`, `justify`.
    pub align: Option<String>,
    /// Wrap text (`fo:wrap-option="wrap"`).
    pub wrap: bool,
    /// §20.386 `style:vertical-align`: `top`, `middle`, `bottom`.
    pub v_align: Option<String>,
    /// §20.176 `fo:border-top` / `-right` / `-bottom` / `-left` values (width, line style,
    /// colour, e.g. `0.75pt solid #000000`).
    pub borders: [Option<String>; 4],
    /// §20.239 `style:diagonal-bl-tr` and §20.240 `style:diagonal-tl-br` (same values).
    pub diagonals: [Option<String>; 2],
    /// §19.474 `style:data-style-name`: a [`NumberStyle::name`].
    pub data_style: Option<String>,
    /// §20.372 `style:text-line-through-style` other than `none`.
    pub strike: bool,
    /// §20.343 `style:rotation-angle`, degrees counter-clockwise (0–359).
    pub rotation: Option<u32>,
    /// §20.219 `style:direction="ttb"`: letters stacked top to bottom.
    pub stacked: bool,
    /// §20.198 `fo:margin-left` of the paragraph, in points (the indent).
    pub indent: Option<f64>,
    /// §20.357 `style:shrink-to-fit`.
    pub shrink: bool,
    /// §16.3 `style:map`: conditional styles, the first matching condition wins.
    pub maps: Vec<StyleMap>,
    /// §20.252 `style:cell-protect` without `protected`: the cell can be edited on a protected
    /// sheet.
    pub unlocked: bool,
    /// `style:cell-protect` with `formula-hidden`.
    pub formula_hidden: bool,
}

/// Protection of a table or of the document structure (`table:protected` /
/// `table:structure-protected`, §19.698 `table:protection-key`, §19.699
/// `table:protection-key-digest-algorithm`).
///
/// The key is written as `bo:protection-key`: the reference spreadsheet refuses to open a file
/// with a `table:protection-key` of any algorithm (observed), and opens one without it as
/// protected with no password.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Protection {
    /// Base64 digest of the password.
    pub key: Option<String>,
    /// Digest algorithm URI.
    pub algorithm: Option<String>,
}

fn write_protection(out: &mut String, p: &Protection) {
    if let Some(k) = &p.key {
        out.push_str(&format!(r#" bo:protection-key="{}""#, escape(k)));
        if let Some(a) = &p.algorithm {
            out.push_str(&format!(
                r#" bo:protection-key-digest-algorithm="{}""#,
                escape(a)
            ));
        }
    }
}

fn read_protection(e: &Element) -> Protection {
    let ns = if e.attr(crate::ns::BO, "protection-key").is_some() {
        crate::ns::BO
    } else {
        TABLE
    };
    Protection {
        key: e.attr(ns, "protection-key").map(str::to_owned),
        algorithm: e
            .attr(ns, "protection-key-digest-algorithm")
            .map(str::to_owned),
    }
}

/// §16.3 `style:map`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyleMap {
    /// §19.477 `style:condition`, e.g. `cell-content()>5`, `cell-content-is-between(1,9)`,
    /// `is-true-formula(MOD([.A1];2)=0)`.
    pub condition: String,
    /// `style:apply-style-name`: a common style ([`SpreadsheetDoc::common_styles`]).
    pub apply_style: String,
    /// `style:base-cell-address`: relative references in the condition start there.
    pub base_cell: Option<String>,
}

/// The two diagonals, in [`CellStyle::diagonals`] order.
const DIAGONALS: [&str; 2] = ["diagonal-bl-tr", "diagonal-tl-br"];

/// The four edges of a cell, in [`CellStyle::borders`] order.
const EDGES: [&str; 4] = ["border-top", "border-right", "border-bottom", "border-left"];

/// One `table:table`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    /// `table:name`.
    pub name: String,
    /// Non-empty cells in row-major order.
    pub cells: Vec<Cell>,
    /// Columns with a width or hidden, in order, not overlapping.
    pub columns: Vec<ColumnRange>,
    /// Rows with a fixed height or hidden, in order, not overlapping.
    pub rows: Vec<RowRange>,
    /// Merged areas.
    pub merges: Vec<MergedRange>,
    /// Cell comments (§14.1 `office:annotation`).
    pub comments: Vec<CellComment>,
    /// Hidden sheet: its table style's §19.689 `table:display="false"`.
    pub hidden: bool,
    /// Page setup, written as the table's master page (§16.9).
    pub page: Option<crate::PageSetup>,
    /// `table:print-ranges` (§19.690): the print area as an ODF address list.
    pub print_ranges: Option<String>,
    /// Cells with a data validation rule (`table:content-validation-name`).
    pub validations: Vec<crate::ValidationArea>,
    /// Frozen (columns, rows) at the top left, kept in `settings.xml` (§3.10) under the
    /// view settings items `HorizontalSplitMode` / `VerticalSplitMode` = 2 and their positions.
    pub freeze: Option<(u32, u32)>,
    /// View settings item `ZoomValue` (percent).
    pub zoom: Option<u32>,
    /// `ShowGrid` = false.
    pub hide_grid: bool,
    /// `HasColumnRowHeaders` = false.
    pub hide_headers: bool,
    /// `TabColor` as `RRGGBB`.
    pub tab_color: Option<String>,
    /// The sheet shown when the document opens (`ActiveTable`).
    pub active: bool,
    /// Columns run right to left: §20.394 `style:writing-mode="rl-tb"` on the table style.
    pub rtl: bool,
    /// `table:protected`: locked cells cannot be edited.
    pub protection: Option<Protection>,
    /// Pictures on the sheet.
    pub images: Vec<SheetImage>,
    /// Charts on the sheet.
    pub charts: Vec<crate::ods_chart::SheetChart>,
    /// Shapes on the sheet.
    pub shapes: Vec<crate::ods_shape::SheetShape>,
    /// Groups of shapes on the sheet.
    pub groups: Vec<crate::ods_shape::SheetGroup>,
    /// Rows (first, last) in `table:table-header-rows` (§9.1.7): repeated on every printed page.
    pub title_rows: Option<(u32, u32)>,
    /// Columns (first, last) in `table:table-header-columns` (§9.1.8).
    pub title_cols: Option<(u32, u32)>,
    /// Conditional formats in the form that also has colour scales, data bars and icon sets.
    pub cond_formats: Vec<crate::ods_cond::CondFormat>,
    /// Rows a manual page break comes before (§20.185 fo:break-before of the row style).
    pub row_breaks: Vec<u32>,
    /// Columns a manual page break comes before.
    pub col_breaks: Vec<u32>,
    /// Sparklines (LibreOffice's `calcext:sparkline-groups`).
    pub sparklines: Vec<crate::ods_extra::SparklineGroup>,
}

/// `new` joined to the title rows or columns found so far.
fn join_titles(titles: &mut Option<(u32, u32)>, first: u32, end: u32) {
    if end > first {
        let (a, b) = titles.unwrap_or((first, end - 1));
        *titles = Some((a.min(first), b.max(end - 1)));
    }
}

/// Opens and closes a header element (`table-header-rows`, `table-header-columns`) around the
/// runs that are titles, inside the outline groups: a header holds no group (§9.1.7).
struct Header {
    element: &'static str,
    open: bool,
}

impl Header {
    fn new(element: &'static str) -> Self {
        Self {
            element,
            open: false,
        }
    }

    fn close(&mut self, out: &mut String) {
        if self.open {
            out.push_str(&format!("</table:{}>", self.element));
            self.open = false;
        }
    }

    /// Before a run: `groups` are the group tags in front of it.
    fn before(&mut self, out: &mut String, groups: &str, title: bool) {
        if !title || !groups.is_empty() {
            self.close(out);
        }
        out.push_str(groups);
        if title && !self.open {
            out.push_str(&format!("<table:{}>", self.element));
            self.open = true;
        }
    }

    /// After a run: `groups` are the group tags behind it.
    fn after(&mut self, out: &mut String, groups: &str) {
        if !groups.is_empty() {
            self.close(out);
        }
        out.push_str(groups);
    }
}

/// What `settings.xml` says about one table's view.
#[derive(Debug, Clone, Default)]
struct TableView {
    freeze: Option<(u32, u32)>,
    zoom: Option<u32>,
    hide_grid: bool,
    hide_headers: Option<bool>,
    tab_color: Option<String>,
}

/// Table views by name, the active table and the view-wide `HasColumnRowHeaders`.
#[derive(Debug, Clone, Default)]
struct ViewSettings {
    tables: std::collections::HashMap<String, TableView>,
    active: Option<String>,
    headers: Option<bool>,
}

/// `settings.xml` with the frozen panes of the sheets, if any.
fn settings_xml(doc: &SpreadsheetDoc) -> Option<Vec<u8>> {
    let differs = |s: &Sheet| {
        s.freeze.is_some_and(|f| f.0 > 0 || f.1 > 0)
            || s.zoom.is_some_and(|z| z != 100)
            || s.hide_grid
            || s.hide_headers
            || s.tab_color.is_some()
    };
    let active = doc.sheets.iter().find(|s| s.active);
    if !doc.sheets.iter().any(differs)
        && active.is_none_or(|a| doc.sheets.first().is_some_and(|f| std::ptr::eq(a, f)))
    {
        return None;
    }
    let item = |name: &str, ty: &str, v: &str| {
        format!(
            r#"<config:config-item config:name="{name}" config:type="{ty}">{}</config:config-item>"#,
            escape(v)
        )
    };
    let mut x = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        r#"<office:document-settings xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
        r#"xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" office:version="1.3">"#,
        r#"<office:settings><config:config-item-set config:name="ooo:view-settings">"#,
        r#"<config:config-item-map-indexed config:name="Views"><config:config-item-map-entry>"#,
        r#"<config:config-item config:name="ViewId" config:type="string">view1</config:config-item>"#,
        r#"<config:config-item-map-named config:name="Tables">"#
    ));
    for s in doc.sheets.iter().filter(|s| differs(s)) {
        x.push_str(&format!(
            r#"<config:config-item-map-entry config:name="{}">"#,
            escape(&s.name)
        ));
        if let Some((cols, rows)) = s.freeze.filter(|f| f.0 > 0 || f.1 > 0) {
            // Split mode 2 = frozen; the position is the number of frozen columns / rows.
            let mode = |n: u32| if n > 0 { "2" } else { "0" };
            x.push_str(&item("HorizontalSplitMode", "short", mode(cols)));
            x.push_str(&item("VerticalSplitMode", "short", mode(rows)));
            x.push_str(&item("HorizontalSplitPosition", "int", &cols.to_string()));
            x.push_str(&item("VerticalSplitPosition", "int", &rows.to_string()));
            x.push_str(&item("ActiveSplitRange", "short", "2"));
            x.push_str(&item("PositionLeft", "int", "0"));
            x.push_str(&item("PositionRight", "int", &cols.to_string()));
            x.push_str(&item("PositionTop", "int", "0"));
            x.push_str(&item("PositionBottom", "int", &rows.to_string()));
        }
        if let Some(z) = s.zoom {
            x.push_str(&item("ZoomType", "short", "0"));
            x.push_str(&item("ZoomValue", "int", &z.clamp(10, 400).to_string()));
        }
        x.push_str(&item(
            "ShowGrid",
            "boolean",
            if s.hide_grid { "false" } else { "true" },
        ));
        x.push_str(&item(
            "HasColumnRowHeaders",
            "boolean",
            if s.hide_headers { "false" } else { "true" },
        ));
        if let Some(c) = s
            .tab_color
            .as_deref()
            .and_then(|c| i64::from_str_radix(c.trim_start_matches('#'), 16).ok())
        {
            x.push_str(&item("TabColor", "int", &c.to_string()));
        }
        x.push_str("</config:config-item-map-entry>");
    }
    x.push_str("</config:config-item-map-named>");
    if let Some(a) = active {
        x.push_str(&item("ActiveTable", "string", &a.name));
        x.push_str(&item(
            "HasColumnRowHeaders",
            "boolean",
            if a.hide_headers { "false" } else { "true" },
        ));
    }
    x.push_str("</config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>");
    Some(x.into_bytes())
}

/// Table views of `settings.xml` (first view only).
fn read_view_settings(settings: &Element) -> ViewSettings {
    use crate::ns::CONFIG;
    let mut out = ViewSettings::default();
    let Some(set) = settings.child(OFFICE, "settings") else {
        return out;
    };
    let views = set
        .children_named(CONFIG, "config-item-set")
        .filter(|s| s.attr(CONFIG, "name") == Some("ooo:view-settings"))
        .flat_map(|s| s.children_named(CONFIG, "config-item-map-indexed"))
        .filter(|m| m.attr(CONFIG, "name") == Some("Views"))
        .flat_map(|m| m.children_named(CONFIG, "config-item-map-entry"));
    let Some(view) = views.into_iter().next() else {
        return out;
    };
    let text = |e: &Element, name: &str| {
        e.children_named(CONFIG, "config-item")
            .find(|i| i.attr(CONFIG, "name") == Some(name))
            .map(|i| paragraph_text(i).trim().to_owned())
    };
    out.active = text(view, "ActiveTable").filter(|t| !t.is_empty());
    out.headers = text(view, "HasColumnRowHeaders").map(|t| t != "false");
    let tables = view
        .children_named(CONFIG, "config-item-map-named")
        .find(|m| m.attr(CONFIG, "name") == Some("Tables"));
    for entry in tables
        .into_iter()
        .flat_map(|t| t.children_named(CONFIG, "config-item-map-entry"))
        .take(10_000)
    {
        let Some(name) = entry.attr(CONFIG, "name") else {
            continue;
        };
        let num = |n: &str| text(entry, n).and_then(|t| t.parse::<i64>().ok());
        let get = |n: &str| num(n).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        let cols = if get("HorizontalSplitMode") == 2 {
            get("HorizontalSplitPosition").min(MAX_COLS - 1)
        } else {
            0
        };
        let rows = if get("VerticalSplitMode") == 2 {
            get("VerticalSplitPosition").min(MAX_ROWS - 1)
        } else {
            0
        };
        out.tables.insert(
            name.to_owned(),
            TableView {
                freeze: (cols > 0 || rows > 0).then_some((cols, rows)),
                zoom: num("ZoomValue")
                    .and_then(|z| u32::try_from(z).ok())
                    .filter(|z| (10..=400).contains(z) && *z != 100),
                hide_grid: text(entry, "ShowGrid").as_deref() == Some("false"),
                hide_headers: text(entry, "HasColumnRowHeaders").map(|t| t == "false"),
                // -1 is LibreOffice's "no colour".
                tab_color: num("TabColor")
                    .filter(|c| (0..=0xFF_FFFF).contains(c))
                    .map(|c| format!("{c:06X}")),
            },
        );
    }
    out
}

/// A comment on a cell: `office:annotation` with `dc:creator` and paragraphs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellComment {
    /// 0-based row.
    pub row: u32,
    /// 0-based column.
    pub col: u32,
    /// `dc:creator`.
    pub author: String,
    /// Paragraphs joined by `\n`.
    pub text: String,
    /// `office:display`: shown at all times.
    pub visible: bool,
    /// Place and size over the sheet, in points: `svg:x`, `svg:y`, `svg:width`, `svg:height`.
    pub rect: Option<[f64; 4]>,
    /// The comments of a thread, whose talk `text` is.
    pub thread: Vec<crate::ods_extra::ThreadComment>,
}

/// Name of the automatic table style that hides a sheet.
const HIDDEN_TABLE: &str = "taHidden";

/// Highest outline level written or read (ECMA-376 §18.3.1.73 `outlineLevel` ≤ 7).
const MAX_OUTLINE: u8 = 7;

/// Opens and closes §9.1.9 `table:table-row-group` / §9.1.10 `table:table-column-group`
/// elements so that `levels[i]` groups surround run `i`. A group whose runs are all hidden is
/// written collapsed (`table:display="false"`).
fn group_tags(levels: &[u8], hidden: &[bool], element: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), String::new()); levels.len()];
    let mut depth = 0u8;
    for i in 0..levels.len() {
        let want = levels[i].min(MAX_OUTLINE);
        while depth > want {
            out[i].0.push_str(&format!("</table:{element}>"));
            depth -= 1;
        }
        while depth < want {
            depth += 1;
            let end = (i..levels.len())
                .find(|&k| levels[k].min(MAX_OUTLINE) < depth)
                .unwrap_or(levels.len());
            let shown = !(i..end).all(|k| hidden[k]);
            out[i].0.push_str(&format!(
                "<table:{element}{}>",
                if shown {
                    ""
                } else {
                    r#" table:display="false""#
                }
            ));
        }
    }
    if let Some(last) = out.last_mut() {
        for _ in 0..depth {
            last.1.push_str(&format!("</table:{element}>"));
        }
    }
    out
}

/// Table style of a sheet without a page setup: hidden and/or right to left.
fn plain_table_style(s: &Sheet) -> Option<&'static str> {
    match (s.hidden, s.rtl) {
        (true, false) => Some(HIDDEN_TABLE),
        (false, true) => Some("taRtl"),
        (true, true) => Some("taHiddenRtl"),
        (false, false) => None,
    }
}

/// §17.15 `style:table-properties` of a table style.
fn table_properties(hidden: bool, rtl: bool) -> String {
    format!(
        r#"<style:table-properties table:display="{}"{}/>"#,
        !hidden,
        if rtl {
            r#" style:writing-mode="rl-tb""#
        } else {
            ""
        }
    )
}

/// A run of columns sharing width and visibility: §9.1.6 `table:table-column` with
/// §19.692 `table:visibility` and §17.16 `style:column-width`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnRange {
    /// 0-based first column.
    pub first: u32,
    /// Number of columns (≥ 1).
    pub count: u32,
    /// Width in points.
    pub width: Option<f64>,
    /// `table:visibility="collapse"`.
    pub hidden: bool,
    /// Outline level: the number of `table:table-column-group` elements around the columns.
    pub level: u8,
}

/// A run of rows with a fixed height or hidden: §9.1.3 `table:table-row` with §17.17.1
/// `style:row-height` (`style:use-optimal-row-height="false"`) and §19.692 `table:visibility`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RowRange {
    /// 0-based first row.
    pub first: u32,
    /// Number of rows (≥ 1).
    pub count: u32,
    /// Fixed height in points.
    pub height: Option<f64>,
    /// `table:visibility="collapse"` or `"filter"`.
    pub hidden: bool,
    /// Outline level: the number of `table:table-row-group` elements around the rows.
    pub level: u8,
}

/// A merged area: the top-left cell's §19.680 `table:number-columns-spanned` and §19.681
/// `table:number-rows-spanned`; the other cells are `table:covered-table-cell`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MergedRange {
    /// 0-based row of the top-left cell.
    pub row: u32,
    /// 0-based column of the top-left cell.
    pub col: u32,
    /// Rows spanned (≥ 1).
    pub rows: u32,
    /// Columns spanned (≥ 1).
    pub cols: u32,
}

/// The cells of an array formula (ODF 1.3 Part 3, §9.1.4 `table:number-matrix-rows-spanned`,
/// `table:number-matrix-columns-spanned`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matrix {
    /// Rows, with that of the formula.
    pub rows: u32,
    /// Columns, with that of the formula.
    pub cols: u32,
    /// The range follows the size of the result (`bo:spills`, an attribute of our own).
    pub spills: bool,
}

/// Most merged areas read from one sheet.
const MAX_MERGES: usize = 100_000;

/// A cell with a value (0-based row / column).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// 0-based row index.
    pub row: u32,
    /// 0-based column index.
    pub col: u32,
    /// Value of the cell.
    pub value: CellValue,
    /// `table:formula` verbatim, including the namespace prefix (e.g. `of:=SUM([.A1:.A3])`).
    pub formula: Option<String>,
    /// The cells the formula fills, for an array formula.
    pub matrix: Option<Matrix>,
    /// `table:style-name` (§19.726), a [`CellStyle::name`].
    pub style: Option<String>,
    /// §6.1.8 `text:a` `xlink:href` around the cell text: a URL, or `#Sheet.A1` in the file.
    pub link: Option<String>,
    /// §19.387 office:title of the link: what it says when pointed at.
    pub link_title: Option<String>,
    /// Text runs of a string cell whose characters are formatted differently (§6.1.7
    /// `text:span`); empty for plain text. `\n` separates paragraphs.
    pub spans: Vec<TextSpan>,
}

/// Pictures read from one sheet at most.
const MAX_IMAGES: usize = 1_000;

/// A picture on a sheet: an ODF 1.3 Part 3 `draw:frame` holding a `draw:image`. Lengths are in
/// points from the sheet's top-left corner (`svg:x`, `svg:y`, `svg:width`, `svg:height`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetImage {
    /// The cell (row, column) whose `table:table-cell` holds the frame (anchored to the cell);
    /// `None`: in the table's `table:shapes` (anchored to the page).
    pub cell: Option<(u32, u32)>,
    /// `svg:x`.
    pub x: f64,
    /// `svg:y`.
    pub y: f64,
    /// `svg:width`.
    pub width: f64,
    /// `svg:height`.
    pub height: f64,
    /// `table:end-cell-address` (an ODF cell address) with `table:end-x` / `table:end-y`, the
    /// bottom-right corner's offset into that cell.
    pub end: Option<(String, f64, f64)>,
    /// `xlink:href` of the `draw:image`: a file of the package (`Pictures/…`).
    pub href: String,
    /// `draw:name`.
    pub name: Option<String>,
    /// `svg:desc`: alternative text.
    pub description: Option<String>,
}

fn pt(v: f64) -> String {
    format!("{}pt", crate::units::fmt_num(v, 2))
}

/// A frame of the sheet: a picture, or chart object `n` (its directory `Object n`).
enum Framed<'a> {
    Image(&'a SheetImage),
    Chart(&'a crate::ods_chart::SheetChart, usize),
    /// A shape and its graphic style number.
    Shape(&'a crate::ods_shape::SheetShape, usize),
    /// A group of shapes and the graphic style number of its first shape.
    Group(&'a crate::ods_shape::SheetGroup, usize),
}

fn write_framed(out: &mut String, f: &Framed<'_>) {
    match f {
        Framed::Image(img) => write_frame(out, img, "image", &img.href),
        Framed::Chart(c, n) => write_frame(out, &c.frame, "object", &format!("./Object {n}")),
        Framed::Shape(sh, n) => crate::ods_shape::write_shape(out, sh, &format!("gr{n}")),
        Framed::Group(g, n) => crate::ods_shape::write_group(out, g, *n),
    }
}

fn write_frame(out: &mut String, img: &SheetImage, kind: &str, href: &str) {
    out.push_str("<draw:frame");
    if let Some(n) = &img.name {
        out.push_str(&format!(r#" draw:name="{}""#, escape(n)));
    }
    out.push_str(&format!(
        r#" svg:width="{}" svg:height="{}" svg:x="{}" svg:y="{}""#,
        pt(img.width.max(0.0)),
        pt(img.height.max(0.0)),
        pt(img.x),
        pt(img.y)
    ));
    if let Some((addr, ex, ey)) = &img.end {
        out.push_str(&format!(
            r#" table:end-cell-address="{}" table:end-x="{}" table:end-y="{}""#,
            escape(addr),
            pt(*ex),
            pt(*ey)
        ));
    }
    out.push_str(&format!(
        r#"><draw:{kind} xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#,
        escape(href)
    ));
    if let Some(d) = &img.description {
        out.push_str(&format!("<svg:desc>{}</svg:desc>", escape(d)));
    }
    out.push_str("</draw:frame>");
}

/// A `draw:frame` with an embedded `draw:image` of the package.
fn read_frame(f: &Element, cell: Option<(u32, u32)>, kind: &str) -> Option<SheetImage> {
    let len = |a: &str| {
        f.attr(SVG, a)
            .or_else(|| f.attr(TABLE, a))
            .and_then(crate::units::parse_length)
            .map_or(0.0, |t| f64::from(t.0) / 20.0)
    };
    let href = f
        .child(DRAW, kind)?
        .attr(XLINK, "href")?
        .trim()
        .trim_start_matches("./");
    if href.is_empty() || href.contains(':') || href.starts_with('/') || href.contains("..") {
        return None;
    }
    Some(SheetImage {
        cell,
        x: len("x"),
        y: len("y"),
        width: len("width"),
        height: len("height"),
        end: f
            .attr(TABLE, "end-cell-address")
            .map(|a| (a.to_owned(), len("end-x"), len("end-y"))),
        href: href.to_owned(),
        name: f.attr(DRAW, "name").map(str::to_owned),
        description: f
            .child(SVG, "desc")
            .map(paragraph_text)
            .filter(|d| !d.is_empty()),
    })
}

/// A run of cell text with an optional §6.1.7 `text:span` style.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpan {
    /// The characters.
    pub text: String,
    /// `text:style-name`, a [`TextStyle::name`].
    pub style: Option<String>,
}

/// An automatic style of family `text` (§16.2, `style:text-properties` §16.27.28). `None`
/// fields are inherited from the cell style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextStyle {
    /// `style:name`.
    pub name: String,
    /// §20.192 `fo:font-weight`.
    pub bold: Option<bool>,
    /// §20.191 `fo:font-style`.
    pub italic: Option<bool>,
    /// §20.389 `style:text-underline-style`.
    pub underline: Option<bool>,
    /// §20.375 `style:text-line-through-style`.
    pub strike: Option<bool>,
    /// §20.187 `fo:font-family`.
    pub font: Option<String>,
    /// §20.190 `fo:font-size` in points.
    pub size: Option<f64>,
    /// §20.180 `fo:color`, `RRGGBB`.
    pub color: Option<String>,
    /// §20.374 `style:text-position`: `super` or `sub`.
    pub position: Option<String>,
}

fn write_text_style(out: &mut String, ts: &TextStyle) {
    let word =
        |b: Option<bool>, on: &str, off: &str| b.map(|b| if b { on } else { off }.to_owned());
    let mut t = String::new();
    if let Some(w) = word(ts.bold, "bold", "normal") {
        t.push_str(&format!(r#" fo:font-weight="{w}""#));
    }
    if let Some(w) = word(ts.italic, "italic", "normal") {
        t.push_str(&format!(r#" fo:font-style="{w}""#));
    }
    match ts.underline {
        Some(true) => t.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#),
        Some(false) => t.push_str(r#" style:text-underline-style="none""#),
        None => {}
    }
    if let Some(w) = word(ts.strike, "solid", "none") {
        t.push_str(&format!(r#" style:text-line-through-style="{w}""#));
    }
    if let Some(f) = &ts.font {
        t.push_str(&format!(r#" fo:font-family="{}""#, escape(f)));
    }
    if let Some(sz) = ts.size {
        t.push_str(&format!(
            r#" fo:font-size="{}pt""#,
            crate::units::fmt_num(sz, 2)
        ));
    }
    if let Some(c) = &ts.color {
        t.push_str(&format!(r##" fo:color="#{}""##, escape(c)));
    }
    if let Some(p) = ts
        .position
        .as_deref()
        .filter(|p| matches!(*p, "super" | "sub"))
    {
        t.push_str(&format!(r#" style:text-position="{p} 58%""#));
    }
    out.push_str(&format!(
        r#"<style:style style:name="{}" style:family="text"><style:text-properties{t}/></style:style>"#,
        escape(&ts.name)
    ));
}

fn read_text_style(st: &Element) -> TextStyle {
    let mut ts = TextStyle {
        name: st.attr(STYLE, "name").unwrap_or_default().to_owned(),
        ..TextStyle::default()
    };
    let Some(e) = st.child(STYLE, "text-properties") else {
        return ts;
    };
    ts.bold = e
        .attr(FO, "font-weight")
        .map(|w| w == "bold" || w.trim().parse::<u32>().is_ok_and(|n| n >= 600));
    ts.italic = e
        .attr(FO, "font-style")
        .map(|v| v == "italic" || v == "oblique");
    ts.underline = e.attr(STYLE, "text-underline-style").map(|u| u != "none");
    ts.strike = e
        .attr(STYLE, "text-line-through-style")
        .map(|u| u != "none");
    ts.font = e
        .attr(STYLE, "font-name")
        .or_else(|| e.attr(FO, "font-family"))
        .map(|f| f.trim_matches(['\'', '"']).to_owned());
    ts.size = e
        .attr(FO, "font-size")
        .and_then(crate::units::parse_length)
        .map(|t| f64::from(t.0) / 20.0);
    ts.color = hex_color(e.attr(FO, "color"));
    ts.position = e.attr(STYLE, "text-position").and_then(|p| {
        let first = p.split_whitespace().next()?;
        match first {
            "super" | "sub" => Some(first.to_owned()),
            pct => {
                let v: f64 = pct.trim_end_matches('%').parse().ok()?;
                (v != 0.0).then(|| if v > 0.0 { "super" } else { "sub" }.to_owned())
            }
        }
    });
    ts
}

/// `xlink:href` and `office:title` of the first `text:a` in a cell's paragraphs.
fn first_link(el: &Element, depth: usize) -> Option<(String, Option<String>)> {
    if depth > dom::MAX_DEPTH {
        return None;
    }
    for e in el.elements() {
        if e.is(TEXT, "a") {
            if let Some(h) = e.attr(crate::ns::XLINK, "href") {
                return Some((h.to_owned(), e.attr(OFFICE, "title").map(str::to_owned)));
            }
        }
        if e.is(OFFICE, "annotation") {
            continue;
        }
        if let Some(h) = first_link(e, depth + 1) {
            return Some(h);
        }
    }
    None
}

/// Cell value by `office:value-type` (§19.385).
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    /// `float`: plain number.
    Float(f64),
    /// `percentage`: number as a fraction (0.25 = 25 %).
    Percentage(f64),
    /// `currency`: amount with an optional currency code.
    Currency {
        /// `office:value`, the amount.
        value: f64,
        /// `office:currency` (ISO 4217 code), if given.
        currency: Option<String>,
    },
    /// `office:date-value` (xsd:date or xsd:dateTime) verbatim.
    Date(String),
    /// `office:time-value` (xsd:duration) verbatim.
    Time(String),
    /// `boolean`.
    Boolean(bool),
    /// `string`: the cell text.
    String(String),
}

/// Collects the plain text of a paragraph applying the white-space rules of
/// ODF 1.3 Part 3, §6.1.2.
struct TextCollector {
    out: String,
    last_space: bool,
    /// `text:style-name` of the innermost `text:span` being read.
    style: Option<String>,
    /// The text split at style changes (only collected when `runs` is set).
    spans: Vec<TextSpan>,
    runs: bool,
}

impl TextCollector {
    fn new(runs: bool) -> Self {
        Self {
            out: String::new(),
            last_space: true,
            style: None,
            spans: Vec::new(),
            runs,
        }
    }

    fn put(&mut self, c: char) {
        self.out.push(c);
        if !self.runs {
            return;
        }
        match self.spans.last_mut() {
            Some(last) if last.style == self.style => last.text.push(c),
            _ => self.spans.push(TextSpan {
                text: c.to_string(),
                style: self.style.clone(),
            }),
        }
    }

    /// Drops a trailing collapsed space.
    fn trim_end(&mut self) {
        if self.last_space && self.out.ends_with(' ') {
            self.out.pop();
            if let Some(last) = self.spans.last_mut() {
                last.text.pop();
                if last.text.is_empty() {
                    self.spans.pop();
                }
            }
        }
    }

    fn walk(&mut self, el: &Element, depth: usize) {
        if depth > dom::MAX_DEPTH {
            return;
        }
        for n in &el.children {
            match n {
                Node::Text(t) => {
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !self.last_space {
                                self.put(' ');
                                self.last_space = true;
                            }
                        } else {
                            self.put(c);
                            self.last_space = false;
                        }
                    }
                }
                Node::Element(e) if e.ns == TEXT => match e.name.as_str() {
                    // §6.1.3 text:s
                    "s" => {
                        let c: usize = e
                            .attr(TEXT, "c")
                            .and_then(|c| c.parse().ok())
                            .unwrap_or(1)
                            .clamp(1, 10_000);
                        for _ in 0..c {
                            self.put(' ');
                        }
                        self.last_space = false;
                    }
                    "tab" => {
                        self.put('\t');
                        self.last_space = false;
                    }
                    "line-break" => {
                        self.put('\n');
                        self.last_space = true;
                    }
                    "note" | "soft-page-break" => {}
                    "span" => {
                        let outer = self.style.clone();
                        if let Some(n) = e.attr(TEXT, "style-name") {
                            self.style = Some(n.to_owned());
                        }
                        self.walk(e, depth + 1);
                        self.style = outer;
                    }
                    _ => self.walk(e, depth + 1),
                },
                Node::Element(e) if e.is(OFFICE, "annotation") => {}
                Node::Element(e) => self.walk(e, depth + 1),
            }
        }
    }
}

/// Plain text of one `text:p` / `text:h`.
pub(crate) fn paragraph_text(p: &Element) -> String {
    let mut c = TextCollector::new(false);
    c.walk(p, 0);
    c.trim_end();
    c.out
}

/// The styled runs of a cell's paragraphs, or nothing when no run has a style.
fn cell_spans(el: &Element) -> Vec<TextSpan> {
    let mut out: Vec<TextSpan> = Vec::new();
    for (i, p) in el
        .elements()
        .filter(|e| e.is(TEXT, "p") || e.is(TEXT, "h"))
        .enumerate()
    {
        let mut c = TextCollector::new(true);
        c.walk(p, 0);
        c.trim_end();
        if i > 0 {
            // The paragraph break joins the run before it.
            match out.last_mut() {
                Some(last) => last.text.push('\n'),
                None => out.push(TextSpan {
                    text: "\n".into(),
                    style: None,
                }),
            }
        }
        for sp in c.spans {
            match out.last_mut() {
                Some(last) if last.style == sp.style => last.text.push_str(&sp.text),
                _ => out.push(sp),
            }
        }
    }
    if out.iter().all(|s| s.style.is_none()) {
        out.clear();
    }
    out
}

/// Text of all `text:p`/`text:h` children joined by `\n`.
pub(crate) fn paragraphs_text(el: &Element) -> String {
    el.elements()
        .filter(|e| e.is(TEXT, "p") || e.is(TEXT, "h"))
        .map(paragraph_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_f64(s: Option<&str>) -> Option<f64> {
    s?.trim().parse().ok()
}

fn cell_value(c: &Element) -> Option<CellValue> {
    let vt = c.attr(OFFICE, "value-type")?;
    let value = || parse_f64(c.attr(OFFICE, "value"));
    Some(match vt {
        "float" => CellValue::Float(value()?),
        "percentage" => CellValue::Percentage(value()?),
        "currency" => CellValue::Currency {
            value: value()?,
            currency: c.attr(OFFICE, "currency").map(str::to_owned),
        },
        "date" => CellValue::Date(c.attr(OFFICE, "date-value")?.to_owned()),
        "time" => CellValue::Time(c.attr(OFFICE, "time-value")?.to_owned()),
        "boolean" => CellValue::Boolean(matches!(
            c.attr(OFFICE, "boolean-value"),
            Some("true" | "1")
        )),
        "string" => CellValue::String(
            c.attr(OFFICE, "string-value")
                .map_or_else(|| paragraphs_text(c), str::to_owned),
        ),
        _ => return None,
    })
}

fn repeat(e: &Element, attr: &str) -> u32 {
    e.attr(TABLE, attr)
        .and_then(|v| v.trim().parse::<u32>().ok())
        .unwrap_or(1)
        .max(1)
}

/// Most cells of a document made by repeating one (`table:number-…-repeated`), a long text
/// counted as several ([`TEXT_UNIT`]).
const MAX_REPEATED: usize = 4_000_000;
/// Bytes of text that count as one more cell.
const TEXT_UNIT: usize = 64;

struct TableReader<'a> {
    /// What is left of [`MAX_REPEATED`].
    repeats: &'a mut usize,
    row: u32,
    title_rows: Option<(u32, u32)>,
    /// Row groups around the rows being read.
    level: u8,
    cells: Vec<Cell>,
    comments: Vec<CellComment>,
    images: Vec<SheetImage>,
    /// Frames embedding a `draw:object` (href: its directory).
    objects: Vec<SheetImage>,
    shapes: Vec<crate::ods_shape::SheetShape>,
    groups: Vec<crate::ods_shape::SheetGroup>,
    graphics: &'a std::collections::HashMap<String, crate::ods_shape::GraphicStyle>,
    validations: Vec<crate::ValidationArea>,
    rows: Vec<RowRange>,
    row_breaks: Vec<u32>,
    merges: Vec<MergedRange>,
    sizes: &'a AxisStyles,
}

impl TableReader<'_> {
    fn rows(&mut self, el: &Element, depth: usize) -> Result<()> {
        if depth > dom::MAX_DEPTH {
            return Ok(());
        }
        for e in el.elements() {
            if e.ns != TABLE {
                continue;
            }
            match e.name.as_str() {
                "table-row" => self.row(e)?,
                "table-row-group" => {
                    self.level = self.level.saturating_add(1);
                    let r = self.rows(e, depth + 1);
                    self.level -= 1;
                    r?;
                }
                "table-rows" => self.rows(e, depth + 1)?,
                "table-header-rows" => {
                    let first = self.row;
                    self.rows(e, depth + 1)?;
                    join_titles(&mut self.title_rows, first, self.row.min(MAX_ROWS));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Counts `n` cells made by repeating.
    fn repeat(&mut self, n: usize) -> Result<()> {
        *self.repeats = (self.repeats.checked_sub(n))
            .ok_or_else(|| OdfError::LimitExceeded("too many cells".into()))?;
        Ok(())
    }

    fn row(&mut self, r: &Element) -> Result<()> {
        let reps = repeat(r, "number-rows-repeated");
        let height = r
            .attr(TABLE, "style-name")
            .and_then(|n| self.sizes.rows.get(n).copied().flatten());
        let row_hidden = hidden(r);
        let count = reps.min(MAX_ROWS.saturating_sub(self.row));
        PageBreaks::add(
            &mut self.row_breaks,
            &self.sizes.row_breaks,
            r,
            self.row,
            count,
        );
        let level = self.level.min(MAX_OUTLINE);
        if count > 0 && (height.is_some() || row_hidden || level > 0) {
            let run = RowRange {
                first: self.row,
                count,
                height,
                hidden: row_hidden,
                level,
            };
            match self.rows.last_mut() {
                Some(last)
                    if last.first + last.count == run.first
                        && last.height == run.height
                        && last.hidden == run.hidden
                        && last.level == run.level =>
                {
                    last.count += run.count;
                }
                _ => self.rows.push(run),
            }
        }
        // Parse once; expand only if the row has values.
        let mut col = 0u32;
        let mut row_cells: Vec<Cell> = Vec::new();
        let mut weight = 0;
        for c in r.elements() {
            if !(c.is(TABLE, "table-cell") || c.is(TABLE, "covered-table-cell")) {
                continue;
            }
            let creps = repeat(c, "number-columns-repeated");
            if let Some(name) = c.attr(TABLE, "content-validation-name") {
                let cols = creps.min(MAX_COLS.saturating_sub(col));
                if count > 0 && cols > 0 && self.validations.len() < MAX_MERGES {
                    match self.validations.last_mut() {
                        // The same rule continues along the row.
                        Some(l) if l.name == name && l.row == self.row && l.col + l.cols == col => {
                            l.cols += cols;
                        }
                        _ => self.validations.push(crate::ValidationArea {
                            row: self.row,
                            col,
                            rows: count,
                            cols,
                            name: name.to_owned(),
                        }),
                    }
                }
            }
            if count > 0 && col < MAX_COLS {
                for f in c.children_named(DRAW, "frame") {
                    if self.images.len() < MAX_IMAGES {
                        self.images
                            .extend(read_frame(f, Some((self.row, col)), "image"));
                    }
                    if self.objects.len() < MAX_IMAGES {
                        self.objects
                            .extend(read_frame(f, Some((self.row, col)), "object"));
                    }
                }
                for e in c.children_named(DRAW, "g") {
                    if self.groups.len() < MAX_IMAGES {
                        self.groups.extend(crate::ods_shape::read_group(
                            e,
                            Some((self.row, col)),
                            self.graphics,
                        ));
                    }
                }
                for e in c.children_named(DRAW, "custom-shape") {
                    if self.shapes.len() < MAX_IMAGES {
                        self.shapes.extend(crate::ods_shape::read_shape(
                            e,
                            Some((self.row, col)),
                            self.graphics,
                        ));
                    }
                }
            }
            if let Some(note) = c.child(OFFICE, "annotation") {
                if count > 0 && col < MAX_COLS && self.comments.len() < MAX_MERGES {
                    self.comments.push(CellComment {
                        row: self.row,
                        col,
                        author: note
                            .child(crate::ns::DC, "creator")
                            .map(paragraph_text)
                            .unwrap_or_default(),
                        text: paragraphs_text(note),
                        visible: note.attr(OFFICE, "display") == Some("true"),
                        thread: crate::ods_extra::read_thread(note),
                        rect: {
                            let of = |name| {
                                note.attr(crate::ns::SVG, name)
                                    .and_then(crate::units::parse_length)
                                    .map(|t| f64::from(t.0) / 20.0)
                            };
                            of("x")
                                .zip(of("y"))
                                .zip(of("width").zip(of("height")))
                                .map(|((x, y), (w, h))| [x, y, w, h])
                        },
                    });
                }
            }
            let span = |a| {
                c.attr(TABLE, a)
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1)
            };
            let (cols, rows) = (span("number-columns-spanned"), span("number-rows-spanned"));
            if (cols > 1 || rows > 1) && c.is(TABLE, "table-cell") {
                'spans: for dr in 0..count {
                    for k in 0..creps {
                        let cc = col.saturating_add(k);
                        if self.merges.len() >= MAX_MERGES {
                            break 'spans;
                        }
                        if cc >= MAX_COLS {
                            break;
                        }
                        self.merges.push(MergedRange {
                            row: self.row + dr,
                            col: cc,
                            rows: rows.min(MAX_ROWS - (self.row + dr)),
                            cols: cols.min(MAX_COLS - cc),
                        });
                    }
                }
            }
            if let Some(v) = cell_value(c) {
                let formula = c
                    .attr(TABLE, "formula")
                    .or_else(|| c.attr(crate::ns::BO, "formula"))
                    .map(str::to_owned);
                let size = |name| -> Option<u32> { c.attr(TABLE, name)?.parse().ok() };
                let matrix = size("number-matrix-rows-spanned")
                    .zip(size("number-matrix-columns-spanned"))
                    .filter(|&(r, c)| {
                        formula.is_some()
                            && (1..=MAX_ROWS).contains(&r)
                            && (1..=MAX_COLS).contains(&c)
                    })
                    .map(|(rows, cols)| Matrix {
                        rows,
                        cols,
                        spills: c.attr(crate::ns::BO, "spills") == Some("true"),
                    });
                let style = c.attr(TABLE, "style-name").map(str::to_owned);
                let link = first_link(c, 0);
                let spans = if matches!(v, CellValue::String(_))
                    && c.attr(OFFICE, "string-value").is_none()
                {
                    cell_spans(c)
                } else {
                    Vec::new()
                };
                let size = match &v {
                    CellValue::String(s) => 1 + s.len() / TEXT_UNIT,
                    _ => 1,
                };
                for k in 0..creps {
                    let cc = col.saturating_add(k);
                    if cc >= MAX_COLS {
                        break;
                    }
                    if k > 0 {
                        self.repeat(size)?;
                    }
                    weight += size;
                    row_cells.push(Cell {
                        row: 0,
                        col: cc,
                        value: v.clone(),
                        formula: formula.clone(),
                        matrix,
                        style: style.clone(),
                        link: link.as_ref().map(|l| l.0.clone()),
                        link_title: link.as_ref().and_then(|l| l.1.clone()),
                        spans: spans.clone(),
                    });
                    if row_cells.len() > MAX_CELLS {
                        return Err(OdfError::LimitExceeded("too many cells".into()));
                    }
                }
            }
            col = col.saturating_add(creps);
        }
        if row_cells.is_empty() {
            self.row = self.row.saturating_add(reps);
            return Ok(());
        }
        for k in 0..reps {
            if self.row >= MAX_ROWS {
                break;
            }
            if k > 0 {
                self.repeat(weight)?;
            }
            if self.cells.len() + row_cells.len() > MAX_CELLS {
                return Err(OdfError::LimitExceeded("too many cells".into()));
            }
            self.cells.extend(row_cells.iter().map(|c| Cell {
                row: self.row,
                ..c.clone()
            }));
            if self.cells.len() > MAX_CELLS {
                return Err(OdfError::LimitExceeded("too many cells".into()));
            }
            self.row += 1;
        }
        Ok(())
    }
}

/// Read an `.ods` package.
pub fn read_ods(bytes: &[u8]) -> Result<SpreadsheetDoc> {
    let pkg = OdfPackage::read(bytes)?;
    pkg.expect_mimetype(MIME_ODS)?;
    let content = dom::parse(pkg.require("content.xml")?, "content.xml")?;
    let ss = content
        .child(OFFICE, "body")
        .and_then(|b| b.child(OFFICE, "spreadsheet"))
        .ok_or_else(|| OdfError::Missing("office:body/office:spreadsheet".into()))?;
    let mut doc = SpreadsheetDoc::default();
    let mut sizes = AxisStyles::default();
    let mut hidden_tables = std::collections::HashSet::new();
    let mut rtl_tables = std::collections::HashSet::new();
    let views = pkg
        .file("settings.xml")
        .and_then(|b| dom::parse(b, "settings.xml").ok())
        .map(|s| read_view_settings(&s))
        .unwrap_or_default();
    // Data styles live in content.xml's automatic styles or in styles.xml.
    let mut codes = Vec::new();
    let mut masters = std::collections::HashMap::new();
    let mut table_masters: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    if let Some(Ok(styles)) = pkg.file("styles.xml").map(|b| dom::parse(b, "styles.xml")) {
        for part in ["styles", "automatic-styles"] {
            if let Some(el) = styles.child(OFFICE, part) {
                crate::numfmt::read_number_styles(el, &mut codes);
            }
        }
        masters = crate::ods_page::read_master_pages(&styles);
        if let Some(common) = styles.child(OFFICE, "styles") {
            doc.common_styles = common
                .children_named(STYLE, "style")
                .filter(|st| st.attr(STYLE, "family") == Some("table-cell"))
                .take(10_000)
                .map(read_cell_style)
                .collect();
        }
    }
    if let Some(auto) = content.child(OFFICE, "automatic-styles") {
        crate::numfmt::read_number_styles(auto, &mut codes);
    }
    let used: std::collections::HashSet<&str> = content
        .child(OFFICE, "automatic-styles")
        .into_iter()
        .flat_map(|a| a.children_named(STYLE, "style"))
        .filter_map(|st| st.attr(STYLE, "data-style-name"))
        .collect();
    // Later definitions (content.xml) win over styles.xml ones of the same name.
    for (name, code) in codes.into_iter().rev() {
        if used.contains(name.as_str()) && !doc.number_styles.iter().any(|n| n.name == name) {
            doc.number_styles.push(NumberStyle { name, code });
        }
    }
    doc.number_styles.reverse();
    let mut graphics = std::collections::HashMap::new();
    if let Some(auto) = content.child(OFFICE, "automatic-styles") {
        for st in auto.children_named(STYLE, "style") {
            let name = st.attr(STYLE, "name").unwrap_or_default().to_owned();
            match st.attr(STYLE, "family") {
                Some("table-cell") => doc.styles.push(read_cell_style(st)),
                Some("text") if doc.text_styles.len() < 10_000 => {
                    doc.text_styles.push(read_text_style(st));
                }
                Some("graphic") if graphics.len() < 10_000 => {
                    graphics.insert(name.clone(), crate::ods_shape::read_graphic_style(st));
                }
                // §17.15 style:table-properties
                Some("table") => {
                    if let Some(m) = st.attr(STYLE, "master-page-name") {
                        table_masters.insert(name.clone(), m.to_owned());
                    }
                    let props = st.child(STYLE, "table-properties");
                    if props
                        .and_then(|p| p.attr(STYLE, "writing-mode"))
                        .is_some_and(|w| w.starts_with("rl"))
                    {
                        rtl_tables.insert(name.clone());
                    }
                    if props.and_then(|p| p.attr(TABLE, "display")) == Some("false") {
                        hidden_tables.insert(name);
                    }
                }
                // §17.16 style:table-column-properties
                Some("table-column") => {
                    sizes.col_breaks.extend(PageBreaks::of(
                        &name,
                        st.child(STYLE, "table-column-properties"),
                    ));
                    let w = st
                        .child(STYLE, "table-column-properties")
                        .and_then(|p| p.attr(STYLE, "column-width"))
                        .and_then(crate::units::parse_length)
                        .map(|t| f64::from(t.0) / 20.0);
                    sizes.columns.insert(name, w);
                }
                // §17.17 style:table-row-properties: only a height that is not optimal is fixed.
                Some("table-row") => {
                    sizes.row_breaks.extend(PageBreaks::of(
                        &name,
                        st.child(STYLE, "table-row-properties"),
                    ));
                    let h = st.child(STYLE, "table-row-properties").and_then(|p| {
                        if p.attr(STYLE, "use-optimal-row-height") == Some("true") {
                            return None;
                        }
                        p.attr(STYLE, "row-height")
                            .and_then(crate::units::parse_length)
                            .map(|t| f64::from(t.0) / 20.0)
                    });
                    sizes.rows.insert(name, h);
                }
                _ => {}
            }
        }
    }
    read_names(ss, None, &mut doc.names);
    if ss.attr(TABLE, "structure-protected") == Some("true") {
        doc.structure_protection = Some(read_protection(ss));
    }
    doc.validations = crate::ods_validation::read_validations(ss);
    doc.data_pilots = crate::ods_pivot::read_data_pilots(ss);
    for list in ss.children_named(TABLE, "database-ranges") {
        for e in list.children_named(TABLE, "database-range") {
            if let Some(target) = e.attr(TABLE, "target-range-address") {
                if doc.database_ranges.len() < 10_000 {
                    doc.database_ranges.push(DatabaseRange {
                        name: e.attr(TABLE, "name").unwrap_or_default().to_owned(),
                        target: target.to_owned(),
                        filter_buttons: e.attr(TABLE, "display-filter-buttons") == Some("true"),
                        without_header: e.attr(TABLE, "contains-header") == Some("false"),
                        totals_row: e.attr(crate::ns::BO, "totals-row") == Some("true"),
                        filter: read_filter(e),
                        sort: e
                            .child(TABLE, "sort")
                            .map(|s| {
                                s.children_named(TABLE, "sort-by")
                                    .filter_map(|b| {
                                        let f =
                                            b.attr(TABLE, "field-number")?.trim().parse().ok()?;
                                        Some((f, b.attr(TABLE, "order") == Some("descending")))
                                    })
                                    .take(64)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        sort_case_sensitive: e
                            .child(TABLE, "sort")
                            .and_then(|s| s.attr(TABLE, "case-sensitive"))
                            == Some("true"),
                    });
                }
            }
        }
    }
    let mut repeats = MAX_REPEATED;
    for (ti, t) in ss.children_named(TABLE, "table").enumerate() {
        read_names(t, Some(ti), &mut doc.names);
        let mut r = TableReader {
            repeats: &mut repeats,
            row: 0,
            title_rows: None,
            level: 0,
            cells: Vec::new(),
            comments: Vec::new(),
            images: Vec::new(),
            objects: Vec::new(),
            shapes: Vec::new(),
            groups: Vec::new(),
            graphics: &graphics,
            validations: Vec::new(),
            rows: Vec::new(),
            row_breaks: Vec::new(),
            merges: Vec::new(),
            sizes: &sizes,
        };
        if let Some(shapes) = t.child(TABLE, "shapes") {
            for f in shapes.children_named(DRAW, "frame").take(MAX_IMAGES) {
                r.images.extend(read_frame(f, None, "image"));
                r.objects.extend(read_frame(f, None, "object"));
            }
            for e in shapes.children_named(DRAW, "g").take(MAX_IMAGES) {
                r.groups
                    .extend(crate::ods_shape::read_group(e, None, &graphics));
            }
            for e in shapes.children_named(DRAW, "custom-shape").take(MAX_IMAGES) {
                r.shapes
                    .extend(crate::ods_shape::read_shape(e, None, &graphics));
            }
        }
        r.rows(t, 0)?;
        // Chart objects of the package.
        let charts: Vec<crate::ods_chart::SheetChart> = r
            .objects
            .iter()
            .filter_map(|frame| {
                let part = format!("{}/content.xml", frame.href.trim_end_matches('/'));
                let mut c = crate::ods_chart::parse_chart(pkg.file(&part)?, &part)?;
                c.frame = frame.clone();
                Some(c)
            })
            .collect();
        // Pictures whose file is in the package.
        r.images.retain(|img| {
            if doc.files.iter().any(|(p, _)| *p == img.href) {
                return true;
            }
            match pkg.file(&img.href) {
                Some(data) => {
                    doc.files.push((img.href.clone(), data.to_vec()));
                    true
                }
                None => false,
            }
        });
        let mut columns = Vec::new();
        let mut title_cols = None;
        let mut col_breaks = Vec::new();
        read_columns(
            t,
            &sizes,
            &mut 0,
            (&mut columns, &mut col_breaks),
            &mut title_cols,
            0,
            0,
        );
        let view = views.tables.get(t.attr(TABLE, "name").unwrap_or_default());
        doc.sheets.push(Sheet {
            name: t.attr(TABLE, "name").unwrap_or_default().to_owned(),
            cells: r.cells,
            columns,
            rows: r.rows,
            merges: r.merges,
            comments: r.comments,
            images: r.images,
            charts,
            shapes: r.shapes,
            groups: r.groups,
            row_breaks: r.row_breaks,
            col_breaks,
            sparklines: crate::ods_extra::read_sparklines(t),
            title_rows: r.title_rows,
            title_cols,
            cond_formats: crate::ods_cond::read_formats(t),
            validations: join_areas(r.validations),
            hidden: t
                .attr(TABLE, "style-name")
                .is_some_and(|n| hidden_tables.contains(n)),
            freeze: view.and_then(|v| v.freeze),
            zoom: view.and_then(|v| v.zoom),
            hide_grid: view.is_some_and(|v| v.hide_grid),
            hide_headers: view
                .and_then(|v| v.hide_headers)
                .unwrap_or(views.headers == Some(false)),
            tab_color: view.and_then(|v| v.tab_color.clone()),
            active: views.active.as_deref() == t.attr(TABLE, "name"),
            rtl: t
                .attr(TABLE, "style-name")
                .is_some_and(|n| rtl_tables.contains(n)),
            protection: (t.attr(TABLE, "protected") == Some("true")).then(|| read_protection(t)),
            print_ranges: t.attr(TABLE, "print-ranges").map(str::to_owned),
            page: t
                .attr(TABLE, "style-name")
                .and_then(|n| table_masters.get(n))
                .and_then(|m| masters.get(m))
                .cloned(),
        });
    }
    Ok(doc)
}

/// Joins validation pieces of consecutive rows with the same columns and rule.
fn join_areas(mut v: Vec<crate::ValidationArea>) -> Vec<crate::ValidationArea> {
    v.sort_by(|a, b| (&a.name, a.col, a.cols, a.row).cmp(&(&b.name, b.col, b.cols, b.row)));
    let mut out: Vec<crate::ValidationArea> = Vec::new();
    for a in v {
        match out.last_mut() {
            Some(l)
                if l.name == a.name
                    && l.col == a.col
                    && l.cols == a.cols
                    && l.row + l.rows == a.row =>
            {
                l.rows += a.rows;
            }
            _ => out.push(a),
        }
    }
    out.sort_by_key(|a| (a.row, a.col));
    out
}

/// Column widths and fixed row heights of the automatic styles, by style name.
#[derive(Default)]
struct AxisStyles {
    columns: std::collections::HashMap<String, Option<f64>>,
    rows: std::collections::HashMap<String, Option<f64>>,
    col_breaks: std::collections::HashMap<String, PageBreaks>,
    row_breaks: std::collections::HashMap<String, PageBreaks>,
}

/// §19.692 `table:visibility`: `collapse` and `filter` both hide.
fn hidden(e: &Element) -> bool {
    matches!(e.attr(TABLE, "visibility"), Some("collapse" | "filter"))
}

/// Appends a run to `runs`, joining it to the previous one when contiguous and alike.
fn push_column(runs: &mut Vec<ColumnRange>, r: ColumnRange) {
    if let Some(last) = runs.last_mut() {
        if last.first + last.count == r.first
            && last.width == r.width
            && last.hidden == r.hidden
            && last.level == r.level
        {
            last.count += r.count;
            return;
        }
    }
    runs.push(r);
}

/// §9.1.6 `table:table-column` elements (also inside column groups and header columns).
fn read_columns(
    el: &Element,
    sizes: &AxisStyles,
    col: &mut u32,
    (out, breaks): (&mut Vec<ColumnRange>, &mut Vec<u32>),
    titles: &mut Option<(u32, u32)>,
    depth: usize,
    level: u8,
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
                let reps = repeat(e, "number-columns-repeated").min(MAX_COLS.saturating_sub(*col));
                let width = e
                    .attr(TABLE, "style-name")
                    .and_then(|n| sizes.columns.get(n).copied().flatten());
                let hidden = hidden(e);
                PageBreaks::add(breaks, &sizes.col_breaks, e, *col, reps);
                let level = level.min(MAX_OUTLINE);
                if reps > 0 && (width.is_some() || hidden || level > 0) {
                    push_column(
                        out,
                        ColumnRange {
                            first: *col,
                            count: reps,
                            width,
                            hidden,
                            level,
                        },
                    );
                }
                *col = col.saturating_add(reps);
            }
            "table-column-group" => {
                let level = level.saturating_add(1);
                read_columns(e, sizes, col, (out, breaks), titles, depth + 1, level);
            }
            "table-columns" => read_columns(e, sizes, col, (out, breaks), titles, depth + 1, level),
            "table-header-columns" => {
                let first = *col;
                read_columns(e, sizes, col, (out, breaks), titles, depth + 1, level);
                join_titles(titles, first, (*col).min(MAX_COLS));
            }
            _ => {}
        }
    }
}

fn hex_color(v: Option<&str>) -> Option<String> {
    let h = v?.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

fn read_cell_style(st: &Element) -> CellStyle {
    let mut cs = CellStyle {
        name: st.attr(STYLE, "name").unwrap_or_default().to_owned(),
        data_style: st.attr(STYLE, "data-style-name").map(str::to_owned),
        ..CellStyle::default()
    };
    for e in st.elements() {
        if e.is(STYLE, "map") {
            if let (Some(c), Some(a)) = (
                e.attr(STYLE, "condition"),
                e.attr(STYLE, "apply-style-name"),
            ) {
                if cs.maps.len() < 64 {
                    cs.maps.push(StyleMap {
                        condition: c.to_owned(),
                        apply_style: a.to_owned(),
                        base_cell: e.attr(STYLE, "base-cell-address").map(str::to_owned),
                    });
                }
            }
            continue;
        }
        if e.is(STYLE, "text-properties") {
            cs.bold = e.attr(FO, "font-weight") == Some("bold");
            cs.italic = e.attr(FO, "font-style") == Some("italic");
            cs.underline = e
                .attr(STYLE, "text-underline-style")
                .is_some_and(|u| u != "none");
            cs.font = e
                .attr(STYLE, "font-name")
                .or_else(|| e.attr(FO, "font-family"))
                .map(|f| f.trim_matches(['\'', '"']).to_owned());
            cs.size = e
                .attr(FO, "font-size")
                .and_then(crate::units::parse_length)
                .map(|t| f64::from(t.0) / 20.0);
            cs.color = hex_color(e.attr(FO, "color"));
            cs.strike = e
                .attr(STYLE, "text-line-through-style")
                .is_some_and(|u| u != "none");
        } else if e.is(STYLE, "table-cell-properties") {
            cs.background = hex_color(e.attr(FO, "background-color"));
            cs.fill = crate::ods_extra::read_fill(e);
            cs.wrap = e.attr(FO, "wrap-option") == Some("wrap");
            cs.rotation = e
                .attr(STYLE, "rotation-angle")
                .and_then(|a| a.trim().trim_end_matches("deg").parse::<f64>().ok())
                .filter(|a| a.is_finite())
                .map(|a| a.round().rem_euclid(360.0) as u32)
                .filter(|a| *a != 0);
            cs.stacked = e.attr(STYLE, "direction") == Some("ttb");
            cs.shrink = e.attr(STYLE, "shrink-to-fit") == Some("true");
            if let Some(p) = e.attr(STYLE, "cell-protect") {
                let words: Vec<&str> = p.split_whitespace().collect();
                let hidden_all = words.contains(&"hidden-and-protected");
                cs.unlocked = !hidden_all && !words.contains(&"protected");
                cs.formula_hidden = hidden_all || words.contains(&"formula-hidden");
            }
            cs.v_align = e
                .attr(STYLE, "vertical-align")
                .filter(|v| matches!(*v, "top" | "middle" | "bottom"))
                .map(str::to_owned);
            // fo:border sets all four edges; an edge's own attribute wins.
            let all = e.attr(FO, "border");
            for (i, edge) in EDGES.iter().enumerate() {
                cs.borders[i] = e
                    .attr(FO, edge)
                    .or(all)
                    .map(str::trim)
                    .filter(|v| !v.is_empty() && *v != "none")
                    .map(str::to_owned);
            }
            for (i, d) in DIAGONALS.iter().enumerate() {
                cs.diagonals[i] = e
                    .attr(STYLE, d)
                    .map(str::trim)
                    .filter(|v| !v.is_empty() && *v != "none")
                    .map(str::to_owned);
            }
        } else if e.is(STYLE, "paragraph-properties") {
            cs.align = e.attr(FO, "text-align").map(str::to_owned);
            cs.indent = e
                .attr(FO, "margin-left")
                .and_then(crate::units::parse_length)
                .map(|t| f64::from(t.0) / 20.0)
                .filter(|pt| *pt > 0.0);
        }
    }
    cs
}

fn write_cell_style(out: &mut String, cs: &CellStyle) {
    out.push_str(&format!(
        r#"<style:style style:name="{}" style:family="table-cell""#,
        escape(&cs.name)
    ));
    if let Some(d) = &cs.data_style {
        out.push_str(&format!(r#" style:data-style-name="{}""#, escape(d)));
    }
    out.push('>');
    if cs.background.is_some()
        || cs.fill.is_some()
        || cs.wrap
        || cs.v_align.is_some()
        || cs.rotation.is_some()
        || cs.stacked
        || cs.shrink
        || cs.unlocked
        || cs.formula_hidden
        || cs.borders.iter().chain(&cs.diagonals).any(Option::is_some)
    {
        out.push_str("<style:table-cell-properties");
        if cs.unlocked || cs.formula_hidden {
            let v = match (cs.unlocked, cs.formula_hidden) {
                (true, false) => "none",
                (true, true) => "formula-hidden",
                _ => "protected formula-hidden",
            };
            out.push_str(&format!(r#" style:cell-protect="{v}""#));
        }
        if let Some(b) = &cs.background {
            out.push_str(&format!(r##" fo:background-color="#{}""##, escape(b)));
        }
        if let Some(f) = &cs.fill {
            crate::ods_extra::write_fill(out, f);
        }
        for (edge, v) in EDGES.iter().zip(&cs.borders) {
            if let Some(v) = v {
                out.push_str(&format!(r#" fo:{edge}="{}""#, escape(v)));
            }
        }
        for (d, v) in DIAGONALS.iter().zip(&cs.diagonals) {
            if let Some(v) = v {
                out.push_str(&format!(r#" style:{d}="{}""#, escape(v)));
            }
        }
        if cs.wrap {
            out.push_str(r#" fo:wrap-option="wrap""#);
        }
        if let Some(v) = &cs.v_align {
            out.push_str(&format!(r#" style:vertical-align="{}""#, escape(v)));
        }
        if let Some(a) = cs.rotation {
            out.push_str(&format!(r#" style:rotation-angle="{}""#, a % 360));
        }
        if cs.stacked {
            out.push_str(r#" style:direction="ttb""#);
        }
        if cs.shrink {
            out.push_str(r#" style:shrink-to-fit="true""#);
        }
        out.push_str("/>");
    }
    if cs.align.is_some() || cs.indent.is_some() {
        out.push_str("<style:paragraph-properties");
        if let Some(a) = &cs.align {
            out.push_str(&format!(r#" fo:text-align="{}""#, escape(a)));
        }
        if let Some(i) = cs.indent {
            out.push_str(&format!(
                r#" fo:margin-left="{}pt""#,
                crate::units::fmt_num(i, 2)
            ));
        }
        out.push_str("/>");
    }
    let mut t = String::new();
    if cs.bold {
        t.push_str(r#" fo:font-weight="bold""#);
    }
    if cs.italic {
        t.push_str(r#" fo:font-style="italic""#);
    }
    if cs.underline {
        t.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#);
    }
    if cs.strike {
        t.push_str(r#" style:text-line-through-style="solid""#);
    }
    if let Some(f) = &cs.font {
        t.push_str(&format!(r#" fo:font-family="{}""#, escape(f)));
    }
    if let Some(sz) = cs.size {
        t.push_str(&format!(
            r#" fo:font-size="{}pt""#,
            crate::units::fmt_num(sz, 2)
        ));
    }
    if let Some(c) = &cs.color {
        t.push_str(&format!(r##" fo:color="#{}""##, escape(c)));
    }
    if !t.is_empty() {
        out.push_str(&format!("<style:text-properties{t}/>"));
    }
    for m in &cs.maps {
        out.push_str(&format!(
            r#"<style:map style:condition="{}" style:apply-style-name="{}""#,
            escape(&m.condition),
            escape(&m.apply_style)
        ));
        if let Some(b) = &m.base_cell {
            out.push_str(&format!(r#" style:base-cell-address="{}""#, escape(b)));
        }
        out.push_str("/>");
    }
    out.push_str("</style:style>");
}

/// Distinct column widths and row heights in use; style `co{i+1}` / `ro{i+1}`.
#[derive(Default)]
struct SizeStyles {
    /// Size and whether a page break comes before.
    columns: Vec<(Option<f64>, bool)>,
    rows: Vec<(Option<f64>, bool)>,
}

impl SizeStyles {
    fn name(
        list: &mut Vec<(Option<f64>, bool)>,
        v: Option<f64>,
        page_break: bool,
        prefix: &str,
    ) -> String {
        let same = |x: Option<f64>| match (x, v) {
            (Some(x), Some(v)) => (x - v).abs() < 1e-6,
            (None, None) => true,
            _ => false,
        };
        let i = list
            .iter()
            .position(|x| x.1 == page_break && same(x.0))
            .unwrap_or_else(|| {
                list.push((v, page_break));
                list.len() - 1
            });
        format!("{prefix}{}", i + 1)
    }
}

/// What a cell position of a row holds when written.
enum Slot<'a> {
    /// A cell with a value (spanning when it is a merge's top-left cell).
    Cell(&'a Cell, Option<&'a MergedRange>),
    /// An empty merge's top-left cell.
    Span(&'a MergedRange),
    /// Inside a merge, not its top-left cell.
    Covered(Option<&'a Cell>),
    /// An empty cell (that has a comment).
    Empty,
}

/// Whether a style breaks the page before and after what it is on (§20.185 fo:break-before,
/// §20.184 fo:break-after).
struct PageBreaks {
    before: bool,
    after: bool,
}

impl PageBreaks {
    /// Most breaks kept of a sheet (a workbook has at most 1026 a direction).
    const MAX: usize = 1026;

    fn of(name: &str, props: Option<&Element>) -> Option<(String, Self)> {
        let on = |a: &str| props.and_then(|p| p.attr(FO, a)) == Some("page");
        let b = Self {
            before: on("break-before"),
            after: on("break-after"),
        };
        (b.before || b.after).then(|| (name.to_owned(), b))
    }

    /// The breaks of `count` rows or columns from `at`, all with the style of `e`.
    fn add(
        out: &mut Vec<u32>,
        styles: &std::collections::HashMap<String, Self>,
        e: &Element,
        at: u32,
        count: u32,
    ) {
        let Some(b) = e.attr(TABLE, "style-name").and_then(|n| styles.get(n)) else {
            return;
        };
        for n in at..at.saturating_add(count) {
            for start in [b.before.then_some(n), b.after.then_some(n + 1)]
                .into_iter()
                .flatten()
            {
                if out.len() >= Self::MAX {
                    return;
                }
                if start > 0 && out.last() != Some(&start) {
                    out.push(start);
                }
            }
        }
    }
}

/// The lines of a text; `\r\n` is one break.
fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// §14.1 `office:annotation`.
fn write_note(out: &mut String, n: &CellComment) {
    out.push_str("<office:annotation");
    if n.visible {
        out.push_str(" office:display=\"true\"");
    }
    if let Some([x, y, w, h]) = n.rect {
        for (name, v) in [("x", x), ("y", y), ("width", w), ("height", h)] {
            out.push_str(&format!(" svg:{name}=\"{}\"", pt(v)));
        }
    }
    out.push('>');
    if !n.author.is_empty() {
        out.push_str("<dc:creator>");
        out.push_str(&escape(&n.author));
        out.push_str("</dc:creator>");
    }
    if let Some(d) = n.thread.first().and_then(|c| c.date.as_deref()) {
        out.push_str(&format!("<dc:date>{}</dc:date>", escape(d)));
    }
    for line in lines(&n.text) {
        out.push_str("<text:p>");
        write_text(out, line);
        out.push_str("</text:p>");
    }
    crate::ods_extra::write_thread(out, &n.thread);
    out.push_str("</office:annotation>");
}

/// A cell's comment and validation rule.
struct Extra<'a> {
    note: Option<&'a CellComment>,
    valid: Option<&'a str>,
    frames: &'a [Framed<'a>],
}

fn write_valid(out: &mut String, x: &Extra<'_>) {
    if let Some(v) = x.valid {
        out.push_str(&format!(
            r#" table:content-validation-name="{}""#,
            escape(v)
        ));
    }
}

/// A cell without a value, spanning a merge, holding a comment or naming a validation rule.
fn write_bare(out: &mut String, element: &str, span: Option<&MergedRange>, x: &Extra<'_>) {
    out.push_str("<table:");
    out.push_str(element);
    if let Some(m) = span {
        write_span(out, m);
    }
    write_valid(out, x);
    if x.note.is_none() && x.frames.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    if let Some(n) = x.note {
        write_note(out, n);
    }
    for f in x.frames {
        write_framed(out, f);
    }
    out.push_str(&format!("</table:{element}>"));
}

/// One `table:table`: columns, then rows written in runs that hold the same content.
fn write_table<'a>(
    out: &mut String,
    sheet: &Sheet,
    sizes: &mut SizeStyles,
    names: impl Iterator<Item = &'a NamedExpression>,
    page_index: Option<usize>,
    objects: (usize, usize),
) {
    use std::collections::BTreeSet;
    out.push_str(&format!(
        r#"<table:table table:name="{}""#,
        escape(&sheet.name)
    ));
    if let Some(k) = page_index {
        out.push_str(&format!(r#" table:style-name="taP{k}""#));
    } else if let Some(name) = plain_table_style(sheet) {
        out.push_str(&format!(r#" table:style-name="{name}""#));
    }
    if let Some(p) = &sheet.protection {
        out.push_str(r#" table:protected="true""#);
        write_protection(out, p);
    }
    if let Some(p) = sheet
        .print_ranges
        .as_deref()
        .filter(|p| !p.trim().is_empty())
    {
        out.push_str(&format!(r#" table:print-ranges="{}""#, escape(p)));
    }
    out.push('>');
    let mut notes: Vec<&CellComment> = sheet
        .comments
        .iter()
        .filter(|n| n.row < MAX_ROWS && n.col < MAX_COLS)
        .collect();
    notes.sort_by_key(|n| (n.row, n.col));
    notes.dedup_by_key(|n| (n.row, n.col));
    // Pictures anchored to cells, by cell; the others go in table:shapes.
    let mut frames: std::collections::BTreeMap<(u32, u32), Vec<Framed<'_>>> =
        std::collections::BTreeMap::new();
    let mut page_frames = Vec::new();
    let mut next_style = objects.1 + sheet.shapes.len() + 1;
    let group_frames: Vec<_> = sheet
        .groups
        .iter()
        .map(|g| {
            let f = (g.cell, Framed::Group(g, next_style));
            next_style += g.shapes.len();
            f
        })
        .collect();
    let all = sheet
        .images
        .iter()
        .map(|i| (i.cell, Framed::Image(i)))
        .chain(
            sheet
                .charts
                .iter()
                .enumerate()
                .map(|(k, c)| (c.frame.cell, Framed::Chart(c, objects.0 + k + 1))),
        )
        .chain(
            sheet
                .shapes
                .iter()
                .enumerate()
                .map(|(k, sh)| (sh.frame.cell, Framed::Shape(sh, objects.1 + k + 1))),
        )
        .chain(group_frames);
    for (cell, f) in all {
        match cell {
            Some((r, c)) if r < MAX_ROWS && c < MAX_COLS => {
                frames.entry((r, c)).or_default().push(f);
            }
            Some(_) => {}
            None => page_frames.push(f),
        }
    }
    if !page_frames.is_empty() {
        out.push_str("<table:shapes>");
        for f in &page_frames {
            write_framed(out, f);
        }
        out.push_str("</table:shapes>");
    }
    let mut cells: Vec<&Cell> = sheet
        .cells
        .iter()
        .filter(|c| c.row < MAX_ROWS && c.col < MAX_COLS)
        .collect();
    cells.sort_by_key(|c| (c.row, c.col));
    cells.dedup_by_key(|c| (c.row, c.col));
    let merges: Vec<MergedRange> = sheet
        .merges
        .iter()
        .filter(|m| m.row < MAX_ROWS && m.col < MAX_COLS && (m.rows > 1 || m.cols > 1))
        .map(|m| MergedRange {
            rows: m.rows.clamp(1, MAX_ROWS - m.row),
            cols: m.cols.clamp(1, MAX_COLS - m.col),
            ..*m
        })
        .collect();
    let title_rows = (sheet.title_rows).filter(|&(a, b)| a <= b && b < MAX_ROWS);
    let title_cols = (sheet.title_cols).filter(|&(a, b)| a <= b && b < MAX_COLS);
    let starts = |list: &[u32], max: u32| -> BTreeSet<u32> {
        list.iter().copied().filter(|&n| n > 0 && n < max).collect()
    };
    let row_breaks = starts(&sheet.row_breaks, MAX_ROWS);
    let col_breaks = starts(&sheet.col_breaks, MAX_COLS);
    let columns: Vec<&ColumnRange> = sheet
        .columns
        .iter()
        .filter(|c| c.count > 0 && c.first < MAX_COLS)
        .collect();
    let ncols = cells
        .iter()
        .map(|c| c.col + 1)
        .chain(notes.iter().map(|n| n.col + 1))
        .chain(frames.keys().map(|&(_, c)| c + 1))
        .chain(
            sheet
                .validations
                .iter()
                .filter(|v| v.col < MAX_COLS)
                .map(|v| v.col.saturating_add(v.cols).min(MAX_COLS)),
        )
        .chain(merges.iter().map(|m| m.col + m.cols))
        .chain(columns.iter().map(|c| (c.first + c.count).min(MAX_COLS)))
        .chain(title_cols.map(|(_, b)| b + 1))
        .chain(col_breaks.iter().map(|c| c + 1))
        .max()
        .unwrap_or(1)
        .max(1);
    let in_title = |t: Option<(u32, u32)>, at: u32| t.is_some_and(|(a, b)| a <= at && at <= b);
    // §9.1.6 table:table-column runs.
    let col_at = |c: u32| {
        columns
            .iter()
            .rev()
            .find(|r| r.first <= c && c - r.first < r.count)
            .map(|r| (r.width, r.hidden, r.level))
    };
    let mut runs = Vec::new();
    let mut c = 0;
    while c < ncols {
        let here = col_at(c);
        let mut n = 1;
        let title = in_title(title_cols, c);
        let page_break = col_breaks.contains(&c);
        while c + n < ncols
            && col_at(c + n) == here
            && in_title(title_cols, c + n) == title
            && !page_break
            && !col_breaks.contains(&(c + n))
        {
            n += 1;
        }
        runs.push((here, n, title, page_break));
        c += n;
    }
    let tags = group_tags(
        &runs
            .iter()
            .map(|(h, ..)| h.map_or(0, |h| h.2))
            .collect::<Vec<_>>(),
        &runs
            .iter()
            .map(|(h, ..)| h.is_some_and(|h| h.1))
            .collect::<Vec<_>>(),
        "table-column-group",
    );
    let mut header = Header::new("table-header-columns");
    for ((here, n, title, page_break), (open, close)) in runs.into_iter().zip(tags) {
        header.before(out, &open, title);
        out.push_str("<table:table-column");
        let (width, hidden, _) = here.unwrap_or_default();
        if width.is_some() || page_break {
            let name = SizeStyles::name(&mut sizes.columns, width, page_break, "co");
            out.push_str(&format!(r#" table:style-name="{name}""#));
        }
        if hidden {
            out.push_str(r#" table:visibility="collapse""#);
        }
        if n > 1 {
            out.push_str(&format!(r#" table:number-columns-repeated="{n}""#));
        }
        out.push_str("/>");
        header.after(out, &close);
    }
    header.close(out);
    // Rows change content only at these rows.
    let mut rows: Vec<&RowRange> = sheet
        .rows
        .iter()
        .filter(|r| r.count > 0 && r.first < MAX_ROWS)
        .collect();
    rows.sort_by_key(|r| r.first);
    let mut by_row: Vec<&MergedRange> = merges.iter().collect();
    by_row.sort_by_key(|m| (m.row, m.col));
    let mut breaks: BTreeSet<u32> = BTreeSet::new();
    breaks.insert(0);
    for c in &cells {
        breaks.insert(c.row);
        breaks.insert(c.row + 1);
    }
    for n in &notes {
        breaks.insert(n.row);
        breaks.insert(n.row + 1);
    }
    for &(r, _) in frames.keys() {
        breaks.insert(r);
        breaks.insert(r + 1);
    }
    let mut areas: Vec<&crate::ValidationArea> = sheet
        .validations
        .iter()
        .filter(|v| v.row < MAX_ROWS && v.col < MAX_COLS && v.rows > 0 && v.cols > 0)
        .collect();
    areas.sort_by_key(|v| (v.row, v.col));
    for v in &areas {
        breaks.insert(v.row);
        breaks.insert(v.row.saturating_add(v.rows).min(MAX_ROWS));
    }
    for m in &merges {
        breaks.insert(m.row);
        breaks.insert(m.row + 1);
        breaks.insert(m.row + m.rows);
    }
    for r in &rows {
        breaks.insert(r.first);
        breaks.insert((r.first + r.count).min(MAX_ROWS));
    }
    for &r in &row_breaks {
        breaks.insert(r);
        breaks.insert(r + 1);
    }
    if let Some((a, b)) = title_rows {
        breaks.insert(a);
        breaks.insert(b + 1);
    }
    let end = breaks.last().copied().unwrap_or(0).max(1);
    breaks.insert(end);
    let bounds: Vec<u32> = breaks.into_iter().filter(|&b| b <= end).collect();
    // Outline groups around the row segments.
    let row_tags = {
        let at = |a: u32| {
            rows.iter()
                .rev()
                .find(|r| r.first <= a && a - r.first < r.count)
                .map_or((0, false), |r| (r.level, r.hidden))
        };
        let segs: Vec<(u8, bool)> = bounds.windows(2).map(|w| at(w[0])).collect();
        group_tags(
            &segs.iter().map(|s| s.0).collect::<Vec<_>>(),
            &segs.iter().map(|s| s.1).collect::<Vec<_>>(),
            "table-row-group",
        )
    };
    let (mut ci, mut ri, mut mi, mut ni, mut vi) = (0, 0, 0, 0, 0);
    let mut live: Vec<&crate::ValidationArea> = Vec::new();
    let mut active: Vec<&MergedRange> = Vec::new();
    let mut header = Header::new("table-header-rows");
    for (w, (open, close)) in bounds.windows(2).zip(&row_tags) {
        let (a, b) = (w[0], w[1]);
        header.before(out, open, in_title(title_rows, a));
        while ri < rows.len() && rows[ri].first.saturating_add(rows[ri].count) <= a {
            ri += 1;
        }
        let props = rows
            .get(ri)
            .filter(|r| r.first <= a)
            .map(|r| (r.height, r.hidden));
        active.retain(|m| a - m.row < m.rows);
        while mi < by_row.len() && by_row[mi].row <= a {
            if a - by_row[mi].row < by_row[mi].rows {
                active.push(by_row[mi]);
            }
            mi += 1;
        }
        out.push_str("<table:table-row");
        let (height, hidden) = props.unwrap_or_default();
        let page_break = row_breaks.contains(&a);
        if height.is_some() || page_break {
            let name = SizeStyles::name(&mut sizes.rows, height, page_break, "ro");
            out.push_str(&format!(r#" table:style-name="{name}""#));
        }
        if hidden {
            out.push_str(r#" table:visibility="collapse""#);
        }
        if b - a > 1 {
            out.push_str(&format!(r#" table:number-rows-repeated="{}""#, b - a));
        }
        out.push('>');
        // The row's slots by column.
        let mut slots: std::collections::BTreeMap<u32, Slot<'_>> =
            std::collections::BTreeMap::new();
        for m in &active {
            for col in m.col..m.col + m.cols {
                let slot = if a == m.row && col == m.col {
                    Slot::Span(m)
                } else {
                    Slot::Covered(None)
                };
                slots.entry(col).or_insert(slot);
            }
        }
        while ci < cells.len() && cells[ci].row < a {
            ci += 1;
        }
        while ci < cells.len() && cells[ci].row == a {
            let cell = cells[ci];
            let slot = match slots.get(&cell.col) {
                Some(Slot::Span(m)) => Slot::Cell(cell, Some(*m)),
                Some(Slot::Covered(_)) => Slot::Covered(Some(cell)),
                _ => Slot::Cell(cell, None),
            };
            slots.insert(cell.col, slot);
            ci += 1;
        }
        let mut row_notes: std::collections::BTreeMap<u32, &CellComment> =
            std::collections::BTreeMap::new();
        while ni < notes.len() && notes[ni].row < a {
            ni += 1;
        }
        while ni < notes.len() && notes[ni].row == a {
            row_notes.insert(notes[ni].col, notes[ni]);
            slots.entry(notes[ni].col).or_insert(Slot::Empty);
            ni += 1;
        }
        let row_frames: std::collections::BTreeMap<u32, &[Framed<'_>]> = frames
            .range((a, 0)..(a, MAX_COLS))
            .map(|(&(_, c), v)| (c, v.as_slice()))
            .collect();
        for &c in row_frames.keys() {
            slots.entry(c).or_insert(Slot::Empty);
        }
        // Validation areas covering this row: every cell names its rule.
        live.retain(|v| a - v.row < v.rows);
        while vi < areas.len() && areas[vi].row <= a {
            if a - areas[vi].row < areas[vi].rows {
                live.push(areas[vi]);
            }
            vi += 1;
        }
        let mut row_valid: std::collections::BTreeMap<u32, &str> =
            std::collections::BTreeMap::new();
        for v in &live {
            for col in v.col..v.col.saturating_add(v.cols).min(MAX_COLS) {
                row_valid.entry(col).or_insert(v.name.as_str());
                slots.entry(col).or_insert(Slot::Empty);
            }
        }
        let mut next = 0u32;
        for (&col, slot) in &slots {
            if col > next {
                write_empty(out, col - next);
            }
            let x = Extra {
                note: row_notes.get(&col).copied(),
                valid: row_valid.get(&col).copied(),
                frames: row_frames.get(&col).copied().unwrap_or_default(),
            };
            match slot {
                Slot::Cell(cell, span) => write_cell(out, cell, "table-cell", *span, &x),
                Slot::Span(m) => write_bare(out, "table-cell", Some(m), &x),
                Slot::Covered(Some(cell)) => {
                    write_cell(out, cell, "covered-table-cell", None, &x);
                }
                Slot::Covered(None) => write_bare(out, "covered-table-cell", None, &x),
                Slot::Empty => write_bare(out, "table-cell", None, &x),
            }
            next = col + 1;
        }
        if slots.is_empty() {
            write_empty(out, ncols);
        }
        out.push_str("</table:table-row>");
        header.after(out, close);
    }
    header.close(out);
    write_names(out, names);
    crate::ods_cond::write_formats(out, &sheet.cond_formats);
    crate::ods_extra::write_sparklines(out, &sheet.sparklines);
    out.push_str("</table:table>");
}

fn write_empty(out: &mut String, n: u32) {
    if n == 1 {
        out.push_str("<table:table-cell/>");
    } else {
        out.push_str(&format!(
            r#"<table:table-cell table:number-columns-repeated="{n}"/>"#
        ));
    }
}

fn write_span(out: &mut String, m: &MergedRange) {
    out.push_str(&format!(
        r#" table:number-columns-spanned="{}" table:number-rows-spanned="{}""#,
        m.cols, m.rows
    ));
}

/// xsd:double lexical form.
fn fmt_double(v: f64) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 { "INF" } else { "-INF" }.into()
    } else {
        format!("{v}")
    }
}

fn write_cell(
    out: &mut String,
    c: &Cell,
    element: &str,
    span: Option<&MergedRange>,
    x: &Extra<'_>,
) {
    out.push_str("<table:");
    out.push_str(element);
    if let Some(m) = span {
        write_span(out, m);
    }
    write_valid(out, x);
    if let Some(st) = &c.style {
        out.push_str(&format!(r#" table:style-name="{}""#, escape(st)));
    }
    if let Some(f) = &c.formula {
        // §19.646 table:formula. Other applications compute a formula again and show an
        // error for what OpenFormula has no syntax for: they get the value alone.
        let name = if crate::formula::is_portable(f) {
            "table:formula"
        } else {
            "bo:formula"
        };
        out.push_str(&format!(r#" {name}="{}""#, escape(f)));
        if let Some(m) = &c.matrix {
            out.push_str(&format!(
                r#" table:number-matrix-rows-spanned="{}" table:number-matrix-columns-spanned="{}""#,
                m.rows, m.cols
            ));
            if m.spills {
                out.push_str(r#" bo:spills="true""#);
            }
        }
    }
    let text = match &c.value {
        CellValue::Float(v) => {
            out.push_str(&format!(
                r#" office:value-type="float" office:value="{}""#,
                fmt_double(*v)
            ));
            fmt_double(*v)
        }
        CellValue::Percentage(v) => {
            out.push_str(&format!(
                r#" office:value-type="percentage" office:value="{}""#,
                fmt_double(*v)
            ));
            format!("{}%", fmt_double(v * 100.0))
        }
        CellValue::Currency { value, currency } => {
            out.push_str(&format!(
                r#" office:value-type="currency" office:value="{}""#,
                fmt_double(*value)
            ));
            if let Some(cur) = currency {
                out.push_str(&format!(r#" office:currency="{}""#, escape(cur)));
            }
            fmt_double(*value)
        }
        CellValue::Date(d) => {
            out.push_str(&format!(
                r#" office:value-type="date" office:date-value="{}""#,
                escape(d)
            ));
            d.clone()
        }
        CellValue::Time(t) => {
            out.push_str(&format!(
                r#" office:value-type="time" office:time-value="{}""#,
                escape(t)
            ));
            t.clone()
        }
        CellValue::Boolean(b) => {
            out.push_str(&format!(
                r#" office:value-type="boolean" office:boolean-value="{b}""#
            ));
            if *b { "TRUE" } else { "FALSE" }.into()
        }
        CellValue::String(s) => {
            out.push_str(r#" office:value-type="string""#);
            s.clone()
        }
    };
    out.push('>');
    if let Some(n) = x.note {
        write_note(out, n);
    }
    for f in x.frames {
        write_framed(out, f);
    }
    // Paragraphs of (text, span style) pieces.
    let mut paras: Vec<Vec<(&str, Option<&str>)>> = vec![Vec::new()];
    if c.spans.is_empty() || !matches!(c.value, CellValue::String(_)) {
        paras = lines(&text).map(|l| vec![(l, None)]).collect();
    } else {
        for sp in &c.spans {
            for (i, piece) in lines(&sp.text).enumerate() {
                if i > 0 {
                    paras.push(Vec::new());
                }
                if let Some(p) = paras.last_mut() {
                    p.push((piece, sp.style.as_deref()));
                }
            }
        }
    }
    for para in paras {
        out.push_str("<text:p>");
        for (piece, style) in para {
            let style = style.filter(|_| !piece.is_empty());
            if let Some(st) = style {
                out.push_str(&format!(r#"<text:span text:style-name="{}">"#, escape(st)));
            }
            if let Some(href) = &c.link {
                write_linked(out, piece, href, c.link_title.as_deref());
            } else {
                write_text(out, piece);
            }
            if style.is_some() {
                out.push_str("</text:span>");
            }
        }
        out.push_str("</text:p>");
    }
    out.push_str("</table:");
    out.push_str(element);
    out.push('>');
}

/// `text` in links to `href` (§6.1.8 text:a) for a cell.
fn write_linked(out: &mut String, text: &str, href: &str, title: Option<&str>) {
    let mut attrs = format!(r#"xlink:type="simple" xlink:href="{}""#, escape(href));
    if let Some(t) = title {
        // §19.387 office:title
        attrs.push_str(&format!(
            r#" office:title="{}""#,
            escape(t).replace('\n', "&#10;")
        ));
    }
    let mut inner = String::new();
    write_text(&mut inner, text);
    write_links(out, &inner, &attrs, "");
}

/// The characters of `inner` (escaped text and empty elements) in links with `attrs`: Calc and
/// Impress drop the `text:span`, `text:s`, `text:tab` and `text:line-break` elements in a link,
/// so these stay outside, with `own` attributes.
pub(crate) fn write_links(out: &mut String, inner: &str, attrs: &str, own: &str) {
    if inner.is_empty() {
        out.push_str(&format!("<text:a {attrs}></text:a>"));
    }
    // Escaped text has no `<` of its own.
    let mut rest = inner;
    while !rest.is_empty() {
        let element = rest.starts_with('<');
        let end = rest.find(if element { "/>" } else { "<" });
        let (piece, after) = rest.split_at(end.unwrap_or(rest.len()));
        if element {
            out.push_str(piece);
            out.push_str(own);
            out.push_str("/>");
            rest = after.strip_prefix("/>").unwrap_or_default();
        } else {
            out.push_str(&format!("<text:a {attrs}>{piece}</text:a>"));
            rest = after;
        }
    }
}

/// Text with spaces/tabs encoded so that they survive white-space collapsing.
pub(crate) fn write_text(out: &mut String, s: &str) {
    let chars: Vec<char> = s.chars().collect();
    let mut ws = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' {
            let mut n = 1;
            while chars.get(i + n) == Some(&' ') {
                n += 1;
            }
            let at_end = i + n == chars.len();
            let literal = usize::from(!ws && !at_end);
            if literal == 1 {
                out.push(' ');
            }
            let rest = n - literal;
            if rest == 1 {
                out.push_str("<text:s/>");
            } else if rest > 1 {
                out.push_str(&format!(r#"<text:s text:c="{rest}"/>"#));
            }
            i += n;
            ws = true;
            continue;
        }
        if c == '\t' {
            out.push_str("<text:tab/>");
        } else {
            out.push_str(&escape(&c.to_string()));
        }
        ws = false;
        i += 1;
    }
}

/// Serialize as an `.ods` package.
pub fn write_ods(doc: &SpreadsheetDoc) -> Result<Vec<u8>> {
    let mut sizes = SizeStyles::default();
    let mut body = String::new();
    crate::ods_validation::write_validations(&mut body, &doc.validations);
    // Sheets with a page setup get their own table style, page layout and master page.
    let paged: Vec<(usize, &Sheet, &crate::PageSetup)> = doc
        .sheets
        .iter()
        .filter_map(|s| s.page.as_ref().map(|p| (s, p)))
        .enumerate()
        .map(|(k, (s, p))| (k + 1, s, p))
        .collect();
    let mut k = 0;
    let mut objects = 0;
    let mut shapes = 0;
    for (i, sheet) in doc.sheets.iter().enumerate() {
        let page_index = sheet.page.is_some().then(|| {
            k += 1;
            k
        });
        write_table(
            &mut body,
            sheet,
            &mut sizes,
            doc.names.iter().filter(|n| n.sheet == Some(i)),
            page_index,
            (objects, shapes),
        );
        objects += sheet.charts.len();
        shapes += sheet.shapes.len() + sheet.groups.iter().map(|g| g.shapes.len()).sum::<usize>();
    }
    write_names(&mut body, doc.names.iter().filter(|n| n.sheet.is_none()));
    write_database_ranges(&mut body, &doc.database_ranges);
    crate::ods_pivot::write_data_pilots(&mut body, &doc.data_pilots);
    let calcext = format!(r#"xmlns:calcext="{}""#, crate::ns::CALCEXT);
    let mut content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {calcext} {XMLNS}>"
    );
    let mut plain: Vec<&Sheet> = doc
        .sheets
        .iter()
        .filter(|s| s.page.is_none() && plain_table_style(s).is_some())
        .collect();
    plain.sort_by_key(|s| plain_table_style(s));
    plain.dedup_by_key(|s| plain_table_style(s));
    // §3.15.3, also without styles: LibreOffice 24.2 crashes on an annotation without it.
    content.push_str("<office:automatic-styles>");
    for s in &plain {
        content.push_str(&format!(
            r#"<style:style style:name="{}" style:family="table">{}</style:style>"#,
            plain_table_style(s).unwrap_or_default(),
            table_properties(s.hidden, s.rtl)
        ));
    }
    // §19.507 style:master-page-name ties a table to its page style.
    for (k, s, _) in &paged {
        content.push_str(&format!(
                r#"<style:style style:name="taP{k}" style:family="table" style:master-page-name="Mp{k}">{}</style:style>"#,
                table_properties(s.hidden, s.rtl)
            ));
    }
    for ns in &doc.number_styles {
        crate::numfmt::write_number_style(&mut content, &ns.name, &ns.code);
    }
    // §17.16 / §17.17 column and row styles, §20.185 fo:break-before.
    let page_break = |s: (Option<f64>, bool)| {
        if s.1 {
            r#" fo:break-before="page""#
        } else {
            ""
        }
    };
    for (i, w) in sizes.columns.iter().enumerate() {
        content.push_str(&format!(
                r#"<style:style style:name="co{}" style:family="table-column"><style:table-column-properties{}{}/></style:style>"#,
                i + 1,
                page_break(*w),
                w.0.map_or_else(String::new, |w| format!(
                    r#" style:column-width="{}pt""#,
                    crate::units::fmt_num(w, 2)
                ))
            ));
    }
    for (i, h) in sizes.rows.iter().enumerate() {
        content.push_str(&format!(
                r#"<style:style style:name="ro{}" style:family="table-row"><style:table-row-properties{}{}/></style:style>"#,
                i + 1,
                page_break(*h),
                h.0.map_or_else(
                    || r#" style:use-optimal-row-height="true""#.to_owned(),
                    |h| format!(
                        r#" style:row-height="{}pt" style:use-optimal-row-height="false""#,
                        crate::units::fmt_num(h, 2)
                    )
                )
            ));
    }
    for cs in &doc.styles {
        write_cell_style(&mut content, cs);
    }
    for ts in &doc.text_styles {
        write_text_style(&mut content, ts);
    }
    for (k, sh) in doc
        .sheets
        .iter()
        .flat_map(|s| {
            s.shapes
                .iter()
                .chain(s.groups.iter().flat_map(|g| &g.shapes))
        })
        .enumerate()
    {
        crate::ods_shape::write_graphic_style(&mut content, &format!("gr{}", k + 1), sh);
    }
    content.push_str("</office:automatic-styles>");
    content.push_str("<office:body><office:spreadsheet");
    if let Some(p) = &doc.structure_protection {
        content.push_str(r#" table:structure-protected="true""#);
        write_protection(&mut content, p);
    }
    content.push('>');
    content.push_str(&body);
    content.push_str("</office:spreadsheet></office:body></office:document-content>");
    let mut styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {XMLNS}><office:styles>"
    );
    for cs in &doc.common_styles {
        write_cell_style(&mut styles, cs);
    }
    styles.push_str("</office:styles>");
    if !paged.is_empty() {
        styles.push_str("<office:automatic-styles>");
        for (k, _, p) in &paged {
            crate::ods_page::write_page_layout(&mut styles, &format!("pm{k}"), p);
        }
        styles.push_str("</office:automatic-styles><office:master-styles>");
        for (k, _, p) in &paged {
            crate::ods_page::write_master_page(
                &mut styles,
                &format!("Mp{k}"),
                &format!("pm{k}"),
                p,
            );
        }
        styles.push_str("</office:master-styles>");
    }
    styles.push_str("</office:document-styles>");
    let mut files = vec![
        ("content.xml", "text/xml", content.into_bytes()),
        ("styles.xml", "text/xml", styles.into_bytes()),
        ("meta.xml", "text/xml", meta_xml()),
    ];
    if let Some(settings) = settings_xml(doc) {
        files.push(("settings.xml", "text/xml", settings));
    }
    // §11 chart sub-documents, numbered as the frames name them.
    let chart_files: Vec<(String, String, Vec<u8>)> = doc
        .sheets
        .iter()
        .flat_map(|s| &s.charts)
        .enumerate()
        .flat_map(|(k, c)| {
            [
                (
                    format!("Object {}/", k + 1),
                    crate::ods_chart::MIME_CHART,
                    Vec::new(),
                ),
                (
                    format!("Object {}/content.xml", k + 1),
                    "text/xml",
                    crate::ods_chart::chart_content_xml(c).into_bytes(),
                ),
            ]
        })
        .map(|(p, m, d)| (p, m.to_owned(), d))
        .collect();
    for (p, m, d) in &chart_files {
        files.push((p.as_str(), m.as_str(), d.clone()));
    }
    for (path, data) in &doc.files {
        let media = match path
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("bmp") => "image/bmp",
            Some("svg") => "image/svg+xml",
            _ => "image/png",
        };
        files.push((path.as_str(), media, data.clone()));
    }
    OdfPackage::write(MIME_ODS, &files)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample() -> SpreadsheetDoc {
        let cell = |row, col, value, formula: Option<&str>| Cell {
            link_title: None,
            row,
            col,
            value,
            formula: formula.map(str::to_owned),
            matrix: None,
            style: (row == 0).then(|| "ce1".to_owned()),
            link: (row == 1 && col == 0).then(|| "https://example.vn/a?b=1&c=2".to_owned()),
            spans: Vec::new(),
        };
        SpreadsheetDoc {
            sheets: vec![
                Sheet {
                    row_breaks: vec![3, 7],
                    col_breaks: vec![2],
                    sparklines: Vec::new(),
                    name: "Bảng lương".into(),
                    cells: vec![
                        cell(0, 0, CellValue::String("Họ và tên".into()), None),
                        cell(0, 1, CellValue::String("Lương".into()), None),
                        cell(1, 0, CellValue::String("  Nguyễn  Văn A ".into()), None),
                        cell(1, 1, CellValue::Float(12_500_000.5), None),
                        cell(
                            2,
                            0,
                            CellValue::String("dòng 1\ndòng 2\tTab <&>".into()),
                            None,
                        ),
                        cell(2, 1, CellValue::Float(-0.1), None),
                        cell(
                            5,
                            3,
                            CellValue::Float(12_499_999.6),
                            Some("of:=SUM([.B2:.B3])"),
                        ),
                        cell(6, 0, CellValue::Percentage(0.125), None),
                        cell(
                            6,
                            2,
                            CellValue::Currency {
                                value: 1500.0,
                                currency: Some("VND".into()),
                            },
                            None,
                        ),
                        cell(7, 0, CellValue::Date("2026-11-05".into()), None),
                        cell(7, 1, CellValue::Time("PT13H45M00S".into()), None),
                        cell(7, 5, CellValue::Boolean(true), Some("of:=TRUE()")),
                        // Kept inside a merged area (a covered cell).
                        cell(9, 1, CellValue::String("ẩn".into()), None),
                        Cell {
                            spans: vec![
                                TextSpan {
                                    text: "H".into(),
                                    style: None,
                                },
                                TextSpan {
                                    text: "2".into(),
                                    style: Some("T1".into()),
                                },
                                TextSpan {
                                    text: "O  đậm\nx".into(),
                                    style: Some("T2".into()),
                                },
                                TextSpan {
                                    text: " thường".into(),
                                    style: None,
                                },
                            ],
                            ..cell(10, 0, CellValue::String("H2O  đậm\nx thường".into()), None)
                        },
                    ],
                    comments: vec![
                        CellComment {
                            thread: Vec::new(),
                            row: 0,
                            col: 1,
                            author: "Kế toán".into(),
                            text: "Lương gộp".into(),
                            visible: true,
                            rect: Some([60.0, 1.5, 120.0, 72.0]),
                        },
                        CellComment {
                            row: 10,
                            col: 2,
                            author: String::new(),
                            text: "trong vùng gộp".into(),
                            ..CellComment::default()
                        },
                    ],
                    columns: vec![
                        ColumnRange {
                            first: 0,
                            count: 1,
                            width: Some(120.5),
                            hidden: false,
                            level: 0,
                        },
                        ColumnRange {
                            first: 2,
                            count: 2,
                            width: None,
                            hidden: true,
                            level: 1,
                        },
                        ColumnRange {
                            first: 5,
                            count: 3,
                            width: Some(30.0),
                            hidden: false,
                            level: 2,
                        },
                    ],
                    rows: vec![
                        RowRange {
                            first: 0,
                            count: 1,
                            height: Some(30.0),
                            hidden: false,
                            level: 0,
                        },
                        RowRange {
                            first: 3,
                            count: 2,
                            height: None,
                            hidden: true,
                            level: 1,
                        },
                        RowRange {
                            first: 100,
                            count: 1_000_000,
                            height: Some(12.75),
                            hidden: true,
                            level: 3,
                        },
                    ],
                    merges: vec![
                        MergedRange {
                            row: 9,
                            col: 0,
                            rows: 2,
                            cols: 3,
                        },
                        // An empty merged area across rows without cells.
                        MergedRange {
                            row: 20,
                            col: 4,
                            rows: 30,
                            cols: 1,
                        },
                    ],
                    hidden: false,
                    freeze: Some((1, 2)),
                    zoom: Some(85),
                    hide_grid: true,
                    tab_color: Some("C00000".into()),
                    hide_headers: false,
                    active: false,
                    rtl: true,
                    shapes: vec![
                        crate::ods_shape::SheetShape {
                            frame: SheetImage {
                                x: 400.0,
                                y: 20.0,
                                width: 50.0,
                                height: 50.0,
                                ..SheetImage::default()
                            },
                            kind: "ooxml-flowChartMagneticDisk".into(),
                            ..Default::default()
                        },
                        crate::ods_shape::SheetShape {
                            frame: SheetImage {
                                cell: Some((20, 1)),
                                x: 60.0,
                                y: 300.0,
                                width: 120.0,
                                height: 45.0,
                                end: Some(("'Bảng lương'.D23".into(), 4.5, 0.0)),
                                href: String::new(),
                                name: Some("Ghi chú".into()),
                                description: Some("Hộp nhắc".into()),
                            },
                            kind: "round-rectangle".into(),
                            text: "Hạn nộp\n<ngày 5>".into(),
                            fill: Some("FFC000".into()),
                            stroke: Some("none".into()),
                        },
                    ],
                    title_rows: Some((0, 0)),
                    title_cols: Some((0, 1)),
                    cond_formats: vec![crate::CondFormat {
                        ranges: "'Bảng lương'.B2:'Bảng lương'.B9".into(),
                        rules: vec![crate::CondRule::IconSet {
                            set: "3Arrows".into(),
                            show_value: false,
                            entries: ["0", "33", "67"]
                                .map(|v| crate::CondEntry {
                                    kind: "percent".into(),
                                    value: v.into(),
                                })
                                .into(),
                        }],
                    }],
                    groups: vec![crate::ods_shape::SheetGroup {
                        cell: Some((30, 2)),
                        end: Some(("'Bảng lương'.F35".into(), 0.0, 0.0)),
                        name: Some("Nhóm 1".into()),
                        shapes: vec![
                            crate::ods_shape::SheetShape {
                                frame: SheetImage {
                                    x: 130.0,
                                    y: 450.0,
                                    width: 60.0,
                                    height: 30.0,
                                    ..SheetImage::default()
                                },
                                kind: "ooxml-homePlate".into(),
                                text: "Bước 1".into(),
                                fill: Some("2F6FB5".into()),
                                stroke: Some("FFFFFF".into()),
                            },
                            crate::ods_shape::SheetShape {
                                frame: SheetImage {
                                    x: 200.0,
                                    y: 450.0,
                                    width: 60.0,
                                    height: 30.0,
                                    ..SheetImage::default()
                                },
                                kind: "ooxml-chevron".into(),
                                text: "Bước 2".into(),
                                ..Default::default()
                            },
                        ],
                    }],
                    charts: vec![crate::ods_chart::SheetChart {
                        frame: SheetImage {
                            cell: Some((12, 4)),
                            x: 200.0,
                            y: 180.0,
                            width: 300.0,
                            height: 200.0,
                            end: Some(("'Bảng lương'.K25".into(), 0.0, 0.0)),
                            href: "Object 1".into(),
                            name: Some("Biểu đồ 1".into()),
                            description: None,
                        },
                        class: "bar".into(),
                        vertical: true,
                        stacked: true,
                        title: Some("Lương\nnăm".into()),
                        legend: Some("bottom".into()),
                        x_title: Some("Người".into()),
                        y_title: None,
                        categories: Some("'Bảng lương'.A2:'Bảng lương'.A3".into()),
                        series: vec![
                            crate::ods_chart::OdsChartSeries {
                                values: Some("'Bảng lương'.B2:'Bảng lương'.B3".into()),
                                label: Some("'Bảng lương'.B1".into()),
                                color: Some("4472C4".into()),
                                ..Default::default()
                            },
                            crate::ods_chart::OdsChartSeries {
                                values: Some("'Bảng lương'.C2:'Bảng lương'.C3".into()),
                                class: Some("line".into()),
                                secondary: true,
                                domains: vec!["'Bảng lương'.D2:'Bảng lương'.D3".into()],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    images: vec![
                        SheetImage {
                            x: 10.0,
                            y: 20.0,
                            width: 30.0,
                            height: 40.0,
                            href: "Pictures/b.jpeg".into(),
                            ..SheetImage::default()
                        },
                        SheetImage {
                            cell: Some((3, 1)),
                            x: 60.5,
                            y: 48.0,
                            width: 120.0,
                            height: 80.25,
                            end: Some(("'Bảng lương'.E9".into(), 4.5, 0.0)),
                            href: "Pictures/a.png".into(),
                            name: Some("Ảnh & 1".into()),
                            description: Some("Biểu trưng <công ty>".into()),
                        },
                    ],
                    protection: Some(Protection {
                        key: Some("qrs=".into()),
                        algorithm: Some(
                            "http://docs.oasis-open.org/office/ns/table/legacy-hash-excel".into(),
                        ),
                    }),
                    print_ranges: Some("'Bảng lương'.A1:'Bảng lương'.C3".into()),
                    page: Some(crate::PageSetup {
                        paper: Some((595.3, 841.9)),
                        landscape: true,
                        scale: Some(85),
                        headings: true,
                        center_v: true,
                        header: crate::HfSet {
                            odd: Some([
                                Vec::new(),
                                vec![crate::HfPart::Sheet],
                                vec![crate::HfPart::Page],
                            ]),
                            ..crate::HfSet::default()
                        },
                        ..crate::PageSetup::default()
                    }),
                    validations: vec![
                        crate::ValidationArea {
                            row: 0,
                            col: 6,
                            rows: 1_000_000,
                            cols: 1,
                            name: "val2".into(),
                        },
                        crate::ValidationArea {
                            row: 1,
                            col: 1,
                            rows: 2,
                            cols: 2,
                            name: "val1".into(),
                        },
                    ],
                },
                Sheet {
                    name: "Trống".into(),
                    hidden: true,
                    active: true,
                    hide_headers: true,
                    rtl: true,
                    comments: vec![
                        // On an empty cell, and on one inside a merged area of another sheet.
                        CellComment {
                            row: 2,
                            col: 3,
                            author: "Nguyễn Văn A".into(),
                            text: "Dòng 1\nDòng  2 <&>".into(),
                            ..CellComment::default()
                        },
                    ],
                    ..Sheet::default()
                },
            ],
            text_styles: vec![
                TextStyle {
                    name: "T1".into(),
                    position: Some("sub".into()),
                    size: Some(8.0),
                    ..TextStyle::default()
                },
                TextStyle {
                    name: "T2".into(),
                    bold: Some(true),
                    italic: Some(false),
                    underline: Some(true),
                    strike: Some(false),
                    font: Some("Tahoma".into()),
                    color: Some("C00000".into()),
                    ..TextStyle::default()
                },
            ],
            styles: vec![CellStyle {
                fill: None,
                name: "ce1".into(),
                unlocked: true,
                formula_hidden: true,
                maps: vec![
                    StyleMap {
                        condition: "cell-content-is-between(1,[.$B$1])".into(),
                        apply_style: "Đỏ".into(),
                        base_cell: Some("'Bảng lương'.A1".into()),
                    },
                    StyleMap {
                        condition: "is-true-formula(MOD(ROW([.A1]);2)=0)".into(),
                        apply_style: "Đỏ".into(),
                        base_cell: None,
                    },
                ],
                bold: true,
                italic: true,
                underline: true,
                font: Some("Liberation Sans".into()),
                size: Some(12.5),
                color: Some("C00000".into()),
                background: Some("FFF2CC".into()),
                align: Some("center".into()),
                wrap: true,
                v_align: Some("middle".into()),
                borders: [
                    Some("0.75pt solid #000000".into()),
                    None,
                    Some("2.25pt double #1F4E79".into()),
                    Some("0.75pt dashed #FF0000".into()),
                ],
                diagonals: [Some("0.75pt solid #00B050".into()), None],
                data_style: Some("N1".into()),
                strike: true,
                rotation: Some(270),
                stacked: false,
                indent: Some(20.0),
                shrink: true,
            }],
            number_styles: vec![NumberStyle {
                name: "N1".into(),
                code: "#,##0.00".into(),
            }],
            names: vec![
                NamedExpression {
                    name: "Lương".into(),
                    expression: "of:=[$'Bảng lương'.$B$2:.$B$3]".into(),
                    sheet: None,
                },
                NamedExpression {
                    name: "Thuế".into(),
                    expression: "of:=0.1".into(),
                    sheet: Some(1),
                },
            ],
            structure_protection: Some(Protection::default()),
            files: vec![
                ("Pictures/b.jpeg".into(), vec![0xff, 0xd8, 0xff, 0]),
                ("Pictures/a.png".into(), b"\x89PNG\r\n\x1a\n".to_vec()),
            ],
            common_styles: vec![CellStyle {
                name: "Đỏ".into(),
                bold: true,
                color: Some("9C0006".into()),
                background: Some("FFC7CE".into()),
                ..CellStyle::default()
            }],
            data_pilots: vec![crate::ods_pivot::DataPilotTable {
                name: "Tổng hợp 1".into(),
                target: "'Bảng lương'.F1:'Bảng lương'.H6".into(),
                source: "'Bảng lương'.A1:'Bảng lương'.C3".into(),
                grand_total: Some("row".into()),
                fields: vec![
                    crate::ods_pivot::DataPilotField {
                        source: "Tên".into(),
                        orientation: "row".into(),
                        ..Default::default()
                    },
                    crate::ods_pivot::DataPilotField {
                        source: "Phòng".into(),
                        orientation: "page".into(),
                        selected_page: "Kế toán".into(),
                        ..Default::default()
                    },
                    crate::ods_pivot::DataPilotField {
                        source: "Lương".into(),
                        orientation: "data".into(),
                        function: Some("sum".into()),
                        ..Default::default()
                    },
                    crate::ods_pivot::DataPilotField {
                        orientation: "column".into(),
                        data_layout: true,
                        ..Default::default()
                    },
                ],
            }],
            database_ranges: vec![
                DatabaseRange {
                    totals_row: false,
                    name: "__Anonymous_Sheet_DB__0".into(),
                    target: "'Bảng lương'.A1:'Bảng lương'.C3".into(),
                    filter_buttons: true,
                    filter: vec![
                        vec![
                            FilterCondition {
                                field: 0,
                                operator: "=".into(),
                                value: "An".into(),
                                set: vec!["An".into(), "Bình".into()],
                                ..FilterCondition::default()
                            },
                            FilterCondition {
                                field: 0,
                                operator: "empty".into(),
                                ..FilterCondition::default()
                            },
                        ],
                        vec![FilterCondition {
                            field: 2,
                            operator: ">".into(),
                            value: "10".into(),
                            numeric: true,
                            set: Vec::new(),
                        }],
                    ],
                    sort: vec![(1, true), (0, false)],
                    sort_case_sensitive: true,
                    without_header: false,
                },
                DatabaseRange {
                    name: "Số_liệu".into(),
                    target: "'Trống'.B2:'Trống'.C9".into(),
                    without_header: true,
                    ..DatabaseRange::default()
                },
            ],
            validations: vec![
                crate::ContentValidation {
                    name: "val1".into(),
                    kind: "decimal".into(),
                    operator: "between".into(),
                    formula1: Some("0".into()),
                    formula2: Some("[.$B$1]".into()),
                    allow_empty: true,
                    show_list: true,
                    base: Some("$'Bảng lương'.$B$2".into()),
                    help: Some(crate::ValidationMessage {
                        title: "Nhập lương".into(),
                        text: "Số dương".into(),
                        display: true,
                        kind: "stop".into(),
                    }),
                    error: Some(crate::ValidationMessage {
                        title: "Sai".into(),
                        text: "Dòng 1\nDòng 2".into(),
                        display: true,
                        kind: "warning".into(),
                    }),
                    ..crate::ContentValidation::default()
                },
                crate::ContentValidation {
                    name: "val2".into(),
                    kind: "list".into(),
                    operator: "between".into(),
                    list_items: vec!["Có".into(), "Không".into()],
                    allow_empty: false,
                    show_list: false,
                    ..crate::ContentValidation::default()
                },
            ],
        }
    }

    /// §19.698: a key under its ODF name makes the reference spreadsheet refuse the file; a file of
    /// another application that has one is still read.
    #[test]
    fn a_protection_key_is_not_written_under_its_odf_name() {
        let p = Protection {
            key: Some("qrs=".into()),
            algorithm: Some("urn:a".into()),
        };
        let mut xml = String::new();
        write_protection(&mut xml, &p);
        assert!(!xml.contains("table:") && xml.contains(" bo:protection-key=\"qrs=\""));
        let doc = SpreadsheetDoc {
            sheets: vec![Sheet {
                name: "S".into(),
                protection: Some(p.clone()),
                ..Sheet::default()
            }],
            ..SpreadsheetDoc::default()
        };
        let ours = write_ods(&doc).unwrap();
        assert_eq!(read_ods(&ours).unwrap().sheets[0].protection, Some(p));
    }

    #[test]
    fn round_trip() {
        let doc = sample();
        let bytes = write_ods(&doc).unwrap();
        // BO_ODS_SAMPLE=<path> keeps the file for schema validation.
        if let Ok(path) = std::env::var("BO_ODS_SAMPLE") {
            std::fs::write(path, &bytes).unwrap();
        }
        assert_eq!(read_ods(&bytes).unwrap(), doc);
    }

    /// §9.1.7 table-header-rows, §9.1.8 table-header-columns: also across outline groups, which a
    /// header cannot hold.
    #[test]
    fn titles_stay_with_and_without_outline_groups() {
        let group = |first, level| RowRange {
            first,
            count: 2,
            level,
            ..RowRange::default()
        };
        for rows in [vec![], vec![group(1, 1)], vec![group(0, 2), group(2, 1)]] {
            let columns = vec![ColumnRange {
                first: 1,
                count: 3,
                level: u8::from(!rows.is_empty()),
                ..ColumnRange::default()
            }];
            let doc = SpreadsheetDoc {
                sheets: vec![Sheet {
                    name: "S".into(),
                    rows,
                    columns: columns.into_iter().filter(|c| c.level > 0).collect(),
                    title_rows: Some((1, 2)),
                    title_cols: Some((0, 1)),
                    ..Sheet::default()
                }],
                ..SpreadsheetDoc::default()
            };
            let back = read_ods(&write_ods(&doc).unwrap()).unwrap();
            let (a, b) = (&doc.sheets[0], &back.sheets[0]);
            assert_eq!(b.title_rows, a.title_rows, "{:?}", a.rows);
            assert_eq!(b.title_cols, a.title_cols, "{:?}", a.rows);
            assert_eq!(b.rows, a.rows);
            assert_eq!(b.columns, a.columns);
        }
    }

    /// The form of LibreOffice's published schema.
    #[test]
    fn conditional_formats_of_libreoffice() {
        use crate::{CondBar, CondEntry, CondFormat, CondRule};
        let ns = crate::ns::CALCEXT;
        let content = format!(
            r##"<office:document-content xmlns:calcext="{ns}" {XMLNS}><office:body><office:spreadsheet><table:table table:name="S"><table:table-column/><table:table-row><table:table-cell/></table:table-row>
            <calcext:conditional-formats>
            <calcext:conditional-format calcext:target-range-address="S.C2:S.C7"><calcext:color-scale><calcext:color-scale-entry calcext:value="0" calcext:type="minimum" calcext:color="#ff0000"/><calcext:color-scale-entry calcext:value="50" calcext:type="percentile" calcext:color="#ffff00"/><calcext:color-scale-entry calcext:value="0" calcext:type="maximum" calcext:color="#00a933"/></calcext:color-scale></calcext:conditional-format>
            <calcext:conditional-format calcext:target-range-address="S.D2:S.D7"><calcext:data-bar calcext:max-length="100" calcext:negative-color="#ff0000" calcext:positive-color="#729fcf" calcext:axis-color="#000000"><calcext:formatting-entry calcext:value="0" calcext:type="auto-minimum"/><calcext:formatting-entry calcext:value="0" calcext:type="auto-maximum"/></calcext:data-bar></calcext:conditional-format>
            <calcext:conditional-format calcext:target-range-address="S.E2:S.E7 S.G1"><calcext:condition calcext:apply-style-name="Good" calcext:value="&gt;5" calcext:base-cell-address="S.E2"/><calcext:unknown/></calcext:conditional-format>
            <calcext:conditional-format calcext:target-range-address="S.F2:S.F7"><calcext:color-scale/></calcext:conditional-format>
            </calcext:conditional-formats></table:table></office:spreadsheet></office:body></office:document-content>"##
        );
        let entry = |kind: &str, value: &str| CondEntry {
            kind: kind.into(),
            value: value.into(),
        };
        let one = |ranges: &str, rule| CondFormat {
            ranges: ranges.into(),
            rules: vec![rule],
        };
        let want = vec![
            one(
                "S.C2:S.C7",
                CondRule::ColorScale(vec![
                    (entry("minimum", "0"), "FF0000".into()),
                    (entry("percentile", "50"), "FFFF00".into()),
                    (entry("maximum", "0"), "00A933".into()),
                ]),
            ),
            one(
                "S.D2:S.D7",
                CondRule::DataBar(CondBar {
                    color: "729FCF".into(),
                    negative: Some("FF0000".into()),
                    axis: Some("000000".into()),
                    axis_position: None,
                    min_length: None,
                    max_length: Some(100),
                    gradient: true,
                    show_value: true,
                    entries: vec![entry("auto-minimum", "0"), entry("auto-maximum", "0")],
                }),
            ),
            one(
                "S.E2:S.E7 S.G1",
                CondRule::Condition {
                    value: ">5".into(),
                    style: "Good".into(),
                    base: Some("S.E2".into()),
                },
            ),
        ];
        let part = ("content.xml", "text/xml", content.into_bytes());
        let doc = read_ods(&OdfPackage::write(MIME_ODS, &[part]).unwrap()).unwrap();
        assert_eq!(doc.sheets[0].cond_formats, want);
        let back = read_ods(&write_ods(&doc).unwrap()).unwrap();
        assert_eq!(back.sheets[0].cond_formats, want);
    }

    #[test]
    fn libreoffice_columns_rows_and_spans() {
        let xml = format!(
            r#"<office:document-content {XMLNS}><office:automatic-styles>
            <style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="0.889in"/></style:style>
            <style:style style:name="co2" style:family="table-column"><style:table-column-properties style:column-width="2.54cm"/></style:style>
            <style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="0.178in" style:use-optimal-row-height="true"/></style:style>
            <style:style style:name="ro2" style:family="table-row"><style:table-row-properties style:row-height="0.5in" style:use-optimal-row-height="false"/></style:style>
            </office:automatic-styles><office:body><office:spreadsheet><table:table table:name="S">
            <table:table-column table:style-name="co2"/>
            <table:table-header-columns><table:table-column table:style-name="co1" table:visibility="collapse"/></table:table-header-columns>
            <table:table-column table:style-name="co1" table:number-columns-repeated="1022"/>
            <table:table-row table:style-name="ro2"><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="2" office:value-type="float" office:value="1"/><table:covered-table-cell/></table:table-row>
            <table:table-row table:style-name="ro1"><table:covered-table-cell table:number-columns-repeated="2"/></table:table-row>
            <table:table-row table:style-name="ro1" table:visibility="filter" table:number-rows-repeated="1048574"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
            </table:table></office:spreadsheet></office:body></office:document-content>"#
        );
        let bytes =
            OdfPackage::write(MIME_ODS, &[("content.xml", "text/xml", xml.into_bytes())]).unwrap();
        let sheet = &read_ods(&bytes).unwrap().sheets[0];
        let widths: Vec<_> = sheet
            .columns
            .iter()
            .map(|c| (c.first, c.count, c.width.map(f64::round), c.hidden))
            .collect();
        assert_eq!(
            widths,
            [
                (0, 1, Some(72.0), false),
                (1, 1, Some(64.0), true),
                (2, 1022, Some(64.0), false)
            ]
        );
        assert_eq!(
            sheet.rows,
            [
                RowRange {
                    first: 0,
                    count: 1,
                    height: Some(36.0),
                    hidden: false,
                    level: 0,
                },
                RowRange {
                    first: 2,
                    count: 1_048_574,
                    height: None,
                    hidden: true,
                    level: 0,
                }
            ]
        );
        assert_eq!(
            sheet.merges,
            [MergedRange {
                row: 0,
                col: 0,
                rows: 2,
                cols: 2
            }]
        );
    }

    #[test]
    fn repeated_cells_and_rows() {
        let xml = format!(
            r#"<office:document-content {XMLNS}><office:body><office:spreadsheet><table:table table:name="S">
            <table:table-row table:number-rows-repeated="3"><table:table-cell table:number-columns-repeated="2" office:value-type="float" office:value="7"/></table:table-row>
            <table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>
            <table:table-row><table:covered-table-cell/><table:table-cell office:value-type="string"><text:p>a<text:s text:c="2"/>b</text:p></table:table-cell></table:table-row>
            </table:table></office:spreadsheet></office:body></office:document-content>"#
        );
        let bytes =
            OdfPackage::write(MIME_ODS, &[("content.xml", "text/xml", xml.into_bytes())]).unwrap();
        let doc = read_ods(&bytes).unwrap();
        let cells = &doc.sheets[0].cells;
        assert_eq!(cells.len(), 7);
        assert_eq!((cells[5].row, cells[5].col), (2, 1));
        assert_eq!(cells[6].row, 1_048_003);
        assert_eq!(cells[6].col, 1);
        assert_eq!(cells[6].value, CellValue::String("a  b".into()));
    }

    #[test]
    fn formulas_openformula_cannot_say_show_their_value_elsewhere() {
        let mut doc = sample();
        let formulas = [
            ("of:=SUM([.A1:.A2])", true),
            ("of:=\"'1'#'S'.B2 T[x]\"&[.A1]", true),
            ("of:=T[[#This Row];[Mã]]*2", false),
            ("of:=['1'#'Bảng giá'.B2]*2", false),
        ];
        doc.sheets[0].cells = (0u32..)
            .zip(formulas)
            .map(|(row, (f, _))| Cell {
                link_title: None,
                row,
                col: 0,
                value: CellValue::Float(200.0),
                formula: Some(f.to_owned()),
                matrix: None,
                style: None,
                link: None,
                spans: Vec::new(),
            })
            .collect();
        let bytes = write_ods(&doc).unwrap();
        let xml = content_of(&doc);
        for (f, plain) in formulas {
            let f = escape(f);
            assert_eq!(
                xml.contains(&format!(r#" table:formula="{f}""#)),
                plain,
                "{f}"
            );
        }
        assert_eq!(
            read_ods(&bytes).unwrap().sheets[0].cells,
            doc.sheets[0].cells
        );
    }

    fn content_of(doc: &SpreadsheetDoc) -> String {
        let bytes = write_ods(doc).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("content.xml").unwrap(), &mut xml).unwrap();
        xml
    }

    #[test]
    fn plain_sheets_have_automatic_styles_and_single_line_breaks() {
        let mut doc = SpreadsheetDoc::default();
        doc.sheets.push(Sheet {
            name: "S".into(),
            cells: vec![Cell {
                link_title: None,
                row: 0,
                col: 0,
                value: CellValue::String("một\r\nhai".into()),
                formula: None,
                matrix: None,
                style: None,
                link: None,
                spans: Vec::new(),
            }],
            ..Sheet::default()
        });
        let xml = content_of(&doc);
        assert!(xml.contains("<office:automatic-styles>"), "{xml}");
        assert!(
            xml.contains("<text:p>một</text:p><text:p>hai</text:p>"),
            "{xml}"
        );
    }

    #[test]
    fn a_link_is_inside_the_spans_of_its_cell() {
        let span = |text: &str, style: Option<&str>| TextSpan {
            text: text.into(),
            style: style.map(str::to_owned),
        };
        let mut doc = sample();
        doc.sheets[0].cells = vec![Cell {
            link_title: None,
            row: 0,
            col: 0,
            value: CellValue::String("đậm thường".into()),
            formula: None,
            matrix: None,
            style: None,
            link: Some("https://example.vn/".into()),
            spans: vec![span("đậm", Some("T1")), span(" thường", None)],
        }];
        // Calc drops the text of a span inside a link.
        let xml = content_of(&doc);
        assert!(xml.contains("đậm</text:a></text:span>"), "{xml}");
        let back = read_ods(&write_ods(&doc).unwrap()).unwrap();
        assert_eq!(back.sheets[0].cells, doc.sheets[0].cells);
    }
}
