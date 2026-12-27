//! Pictures linked to a range of cells: a §20.5.2.25 `pic` with the extension `a14:cameraTool`
//! ([MS-ODRAWXML] `CT_CameraTool`, `cellRange`). Excel wraps its anchor in an
//! `mc:AlternateContent` (ECMA-376 Part 3, §9) with an empty fallback.

use bo_opc::xml::escape;

use crate::chart::{parse_dom, Node};

/// The range in the extensions of `n`, a picture or its `cNvPicPr`.
pub(crate) fn range(n: &Node) -> Option<&str> {
    let mut found = Vec::new();
    n.descendants("cameraTool", &mut found);
    found.first()?.attr("cellRange").map(str::trim)
}

/// The range of the object `xml` of the model.
pub(crate) fn range_in(xml: &str) -> Option<String> {
    xml.contains("cameraTool")
        .then(|| parse_dom(xml.as_bytes(), "drawing"))?
        .and_then(|n| range(&n).map(str::to_owned))
}

/// The extension list with `range`, for the model.
pub(crate) fn extension(range: &str) -> String {
    format!(
        r#"<a:extLst><a:ext uri="{{84589F7E-364E-4C9E-8A38-B11213B215E9}}"><a14:cameraTool xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" cellRange="{}"/></a:ext></a:extLst>"#,
        escape(range)
    )
}

/// The anchor `xml` of the file with another range.
pub(crate) fn with_range(xml: &str, range: &str) -> Option<String> {
    let tag = xml.find("cameraTool")?;
    let end = tag + xml[tag..].find('>')?;
    let start = tag + xml[tag..end].find("cellRange=")? + "cellRange=".len();
    let quote = xml[start..].chars().next()?;
    let start = start + 1;
    let stop = start + xml[start..].find(quote)?;
    Some([&xml[..start], &escape(range), &xml[stop..]].concat())
}

/// The anchor in `top`, a child of the drawing: itself, or the one of a linked picture in
/// alternate content.
pub(crate) fn anchor(top: &Node) -> &Node {
    if top.name != "AlternateContent" {
        return top;
    }
    top.child("Choice")
        .and_then(|c| {
            c.children
                .iter()
                .find(|a| a.child("pic").is_some_and(|p| range(p).is_some()))
        })
        .unwrap_or(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_in_the_file_is_changed_in_place() {
        let xml = r#"<xdr:pic><a14:cameraTool cellRange="$A$1:$B$2" spid="_x0000_s1"/></xdr:pic>"#;
        let new = with_range(xml, "'A & B'!$C$3").unwrap();
        assert_eq!(
            new,
            r#"<xdr:pic><a14:cameraTool cellRange="&apos;A &amp; B&apos;!$C$3" spid="_x0000_s1"/></xdr:pic>"#
        );
        assert_eq!(range_in(&new).as_deref(), Some("'A & B'!$C$3"));
        assert_eq!(range_in("<xdr:pic/>"), None);
        assert_eq!(with_range("<xdr:pic/>", "A1"), None);
    }
}
