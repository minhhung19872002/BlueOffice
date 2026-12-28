//! Alternative text of a table: `x14:table` in the `extLst` of the table part ([MS-XLSX]
//! 2.6.70 CT_Table: `altText`, the title, and `altTextSummary`, the description).

use crate::cf_ext::{split_ext, with_first_ext};
use bo_model::sheet::{RawXml, Table};
use bo_opc::xml::escape;

const EXT_TABLE: &str = "{504A1905-F514-4f6f-8877-14C23A59335A}";
const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";

/// Title and description; empty where the table has none.
#[must_use]
pub fn table_alt_text(t: &Table) -> (String, String) {
    let found = t.unknown.iter().find_map(|u| split_ext(&u.xml, EXT_TABLE));
    let node = found
        .as_ref()
        .and_then(|(ext, _)| ext.first()?.children.iter().find(|c| c.local == "table"));
    let text = |name: &str| {
        node.and_then(|n| n.attr(name))
            .map(str::to_owned)
            .unwrap_or_default()
    };
    (text("altText"), text("altTextSummary"))
}

/// Gives the table a title and a description, or takes them away.
pub fn set_table_alt_text(t: &mut Table, title: &str, description: &str) {
    let mut rest: Vec<RawXml> = Vec::with_capacity(t.unknown.len());
    for u in &t.unknown {
        match split_ext(&u.xml, EXT_TABLE) {
            Some((_, Some(xml))) => rest.push(RawXml {
                after: u.after.clone(),
                xml,
            }),
            Some((_, None)) => {}
            None => rest.push(u.clone()),
        }
    }
    if !title.is_empty() || !description.is_empty() {
        let attr = |name: &str, v: &str| {
            if v.is_empty() {
                String::new()
            } else {
                format!(" {name}=\"{}\"", escape(v))
            }
        };
        let ext = format!(
            "<ext uri=\"{EXT_TABLE}\" xmlns:x14=\"{X14_NS}\"><x14:table{}{}/></ext>",
            attr("altText", title),
            attr("altTextSummary", description)
        );
        rest = with_first_ext(&rest, &ext);
    }
    t.unknown = rest;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_and_description_come_and_go() {
        let mut t = Table {
            unknown: vec![RawXml {
                after: "extLst".into(),
                xml: "<extLst><ext uri=\"{X}\"><a/></ext></extLst>".into(),
            }],
            ..Table::default()
        };
        let kept = t.unknown.clone();
        set_table_alt_text(&mut t, "Sales <1> & \"2\"", "By month");
        assert_eq!(
            table_alt_text(&t),
            ("Sales <1> & \"2\"".to_owned(), "By month".to_owned())
        );
        assert_eq!(t.unknown.len(), 1);
        set_table_alt_text(&mut t, "", "Only this");
        assert_eq!(table_alt_text(&t), (String::new(), "Only this".to_owned()));
        set_table_alt_text(&mut t, "", "");
        assert_eq!(table_alt_text(&t), (String::new(), String::new()));
        assert_eq!(t.unknown, kept);
    }
}
