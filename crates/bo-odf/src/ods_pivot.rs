//! DataPilot (pivot) tables (ODF 1.3 Part 3, §9.6 `table:data-pilot-tables`): a report at
//! `table:target-range-address` summarising `table:source-cell-range` by its column labels.

use crate::dom::{escape, Element};
use crate::ns::TABLE;

/// §9.6.7 `table:data-pilot-field`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataPilotField {
    /// `table:source-field-name`: the column label of the source (empty for the data layout
    /// field).
    pub source: String,
    /// `table:orientation`: `row`, `column`, `data`, `page` or `hidden`.
    pub orientation: String,
    /// `table:selected-page` of a page field (empty: all items).
    pub selected_page: String,
    /// `table:function` of a data field (§19.643: `sum`, `count`, `average`, …).
    pub function: Option<String>,
    /// `table:is-data-layout-field`: the pseudo field that lays out several data fields.
    pub data_layout: bool,
}

/// §9.6.3 `table:data-pilot-table`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataPilotTable {
    /// `table:name`.
    pub name: String,
    /// `table:target-range-address`: where the report is.
    pub target: String,
    /// §9.6.5 `table:source-cell-range/@table:cell-range-address`, labels in its first row.
    pub source: String,
    /// `table:grand-total` (`none`, `row`, `column`, `both`; `None`: both).
    pub grand_total: Option<String>,
    /// The fields, in their order on each axis.
    pub fields: Vec<DataPilotField>,
}

/// §9.6.2 `table:data-pilot-tables` (only tables over a cell range with fields are written).
pub(crate) fn write_data_pilots(out: &mut String, tables: &[DataPilotTable]) {
    let tables: Vec<&DataPilotTable> = tables
        .iter()
        .filter(|t| !t.source.is_empty() && !t.target.is_empty() && !t.fields.is_empty())
        .collect();
    if tables.is_empty() {
        return;
    }
    out.push_str("<table:data-pilot-tables>");
    for t in tables {
        out.push_str(&format!(
            r#"<table:data-pilot-table table:name="{}" table:target-range-address="{}""#,
            escape(&t.name),
            escape(&t.target)
        ));
        if let Some(g) = &t.grand_total {
            out.push_str(&format!(r#" table:grand-total="{}""#, escape(g)));
        }
        out.push_str(&format!(
            r#"><table:source-cell-range table:cell-range-address="{}"/>"#,
            escape(&t.source)
        ));
        for f in &t.fields {
            out.push_str(&format!(
                r#"<table:data-pilot-field table:source-field-name="{}" table:orientation="{}""#,
                escape(&f.source),
                escape(&f.orientation)
            ));
            if f.orientation == "page" {
                out.push_str(&format!(
                    r#" table:selected-page="{}""#,
                    escape(&f.selected_page)
                ));
            }
            if f.data_layout {
                out.push_str(r#" table:is-data-layout-field="true""#);
            }
            if let Some(func) = &f.function {
                out.push_str(&format!(r#" table:function="{}""#, escape(func)));
            }
            out.push_str("/>");
        }
        out.push_str("</table:data-pilot-table>");
    }
    out.push_str("</table:data-pilot-tables>");
}

/// The DataPilot tables of `office:spreadsheet` over cell ranges (at most 1000, 1000 fields each).
pub(crate) fn read_data_pilots(ss: &Element) -> Vec<DataPilotTable> {
    let mut out = Vec::new();
    for list in ss.children_named(TABLE, "data-pilot-tables") {
        for t in list.children_named(TABLE, "data-pilot-table") {
            if out.len() >= 1_000 {
                return out;
            }
            let (Some(target), Some(source)) = (
                t.attr(TABLE, "target-range-address"),
                t.child(TABLE, "source-cell-range")
                    .and_then(|s| s.attr(TABLE, "cell-range-address")),
            ) else {
                continue;
            };
            out.push(DataPilotTable {
                name: t.attr(TABLE, "name").unwrap_or_default().to_owned(),
                target: target.to_owned(),
                source: source.to_owned(),
                grand_total: t.attr(TABLE, "grand-total").map(str::to_owned),
                fields: t
                    .children_named(TABLE, "data-pilot-field")
                    .take(1_000)
                    .map(|f| DataPilotField {
                        source: f
                            .attr(TABLE, "source-field-name")
                            .unwrap_or_default()
                            .to_owned(),
                        orientation: f.attr(TABLE, "orientation").unwrap_or("hidden").to_owned(),
                        selected_page: f
                            .attr(TABLE, "selected-page")
                            .unwrap_or_default()
                            .to_owned(),
                        function: f.attr(TABLE, "function").map(str::to_owned),
                        data_layout: f.attr(TABLE, "is-data-layout-field") == Some("true"),
                    })
                    .collect(),
            });
        }
    }
    out
}
