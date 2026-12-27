//! Pictures that show a range of cells as it is now ("linked picture"): a §20.5.2.25 `pic`
//! whose `cNvPicPr` has the extension `a14:cameraTool` ([MS-ODRAWXML] `CT_CameraTool`) with the
//! range in `cellRange`. The reference in it follows inserted cells and renamed sheets.

use bo_model::sheet::SheetShapeGroup;

const TAG: &str = "cameraTool";
const ATTR: &str = " cellRange=\"";

/// Place of the reference in the element.
fn span(xml: &str) -> Option<(usize, usize)> {
    let tag = xml.find(TAG)?;
    let end = tag + xml[tag..].find('>')?;
    let start = tag + xml[tag..end].find(ATTR)? + ATTR.len();
    Some((start, start + xml[start..end].find('"')?))
}

/// The range a picture shows; `None`: not a linked picture.
#[must_use]
pub fn range_of(xml: &str) -> Option<String> {
    let (a, b) = span(xml)?;
    let text = bo_opc::xml::unescape(&xml[a..b]);
    Some(text.trim().to_owned())
}

/// The picture with another range.
fn with_range(xml: &str, range: &str) -> Option<String> {
    let (a, b) = span(xml)?;
    Some([&xml[..a], &bo_opc::xml::escape(range), &xml[b..]].concat())
}

/// The extension list of a picture that shows `range`.
#[must_use]
pub fn extension(range: &str) -> String {
    format!(
        r#"<a:extLst><a:ext uri="{{84589F7E-364E-4C9E-8A38-B11213B215E9}}"><a14:cameraTool xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main"{ATTR}{}"/></a:ext></a:extLst>"#,
        bo_opc::xml::escape(range)
    )
}

/// Passes the range of a linked picture through `adjust` (`None` keeps it).
pub(crate) fn adjust(g: &mut SheetShapeGroup, adjust: &dyn Fn(&str) -> Option<String>) {
    let new = range_of(&g.grp_sp)
        .and_then(|r| adjust(&r))
        .and_then(|r| with_range(&g.grp_sp, &r));
    if let Some(xml) = new {
        // One of the file stays there: saving gives it the range.
        g.grp_sp = xml;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_is_read_and_written() {
        let xml = format!(
            "<xdr:pic><xdr:cNvPicPr>{}</xdr:cNvPicPr></xdr:pic>",
            extension("'A & B'!$A$1:$C$4")
        );
        assert_eq!(range_of(&xml).as_deref(), Some("'A & B'!$A$1:$C$4"));
        let mut g = SheetShapeGroup {
            grp_sp: xml,
            in_file: true,
            ..SheetShapeGroup::default()
        };
        adjust(&mut g, &|_| None);
        assert_eq!(range_of(&g.grp_sp).as_deref(), Some("'A & B'!$A$1:$C$4"));
        adjust(&mut g, &|r| Some(r.replace('4', "5")));
        assert_eq!(range_of(&g.grp_sp).as_deref(), Some("'A & B'!$A$1:$C$5"));
        assert_eq!(range_of("<xdr:pic/>"), None);
        assert_eq!(range_of("<a14:cameraTool"), None);
    }
}
