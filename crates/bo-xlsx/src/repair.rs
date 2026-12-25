//! Parts BlueSheet wrote before 2026-12-25 in forms the schema allows but desktop spreadsheets
//! refuse to open. They are put right when a file is read, so that the next save is clean.
//! Files of other software do not have these forms and stay as they are.

use crate::chart_write::{SER_AXIS, SER_AXIS_ID, SURFACE_VIEW};
use crate::pivot_write::VERSION;
use crate::slicer::{EXT_WB_TABLE_SLICER_CACHES, NS_X15};
use crate::styles::{ext_range, EXT_DXFS, EXT_TIMELINE_DXFS, EXT_TIMELINE_STYLES, X15_NS};
use bo_opc::Package;

/// The identifier once written for the workbook's list of table slicer caches; it is the one of
/// the slicer style formats (`x14:dxfs`).
const OLD_TABLE_SLICER_CACHES: &str = "{46F421CA-312F-682f-3DD2-61675219B42D}";

/// Puts the parts of `pkg` right.
pub(crate) fn repair(pkg: &mut Package, workbook: &str) {
    let fixed: Vec<(String, String)> = pkg
        .parts()
        .iter()
        .filter_map(|p| {
            let fix: fn(&str) -> Option<String> = if p.name == workbook {
                slicer_caches
            } else if p.name == "/xl/styles.xml" {
                frame_styles
            } else if p.name.starts_with("/xl/charts/chart") {
                surface
            } else if p.name.starts_with("/xl/pivotCache/pivotCacheDefinition") {
                calculated_items
            } else if p.name.starts_with("/xl/pivotTables/pivotTable") {
                page_items
            } else {
                return None;
            };
            Some((p.name.clone(), fix(std::str::from_utf8(&p.data).ok()?)?))
        })
        .collect();
    for (name, xml) in fixed {
        pkg.put_part(&name, xml.into_bytes());
    }
}

/// On save: raises the version of pivot tables that have a slicer or a timeline, and of their
/// caches, where it is too old for them (see [`VERSION`]).
pub(crate) fn sliced_pivots(pkg: &mut Package) {
    let mut named: Vec<(String, u32)> = Vec::new();
    for p in pkg.parts() {
        let least = if p.name.starts_with("/xl/slicerCaches/") {
            4
        } else if p.name.starts_with("/xl/timelineCaches/") {
            5
        } else {
            continue;
        };
        let xml = String::from_utf8_lossy(&p.data);
        for tag in xml.split("pivotTable ").skip(1) {
            named.extend(attr(tag, "name").map(|n| (n.to_owned(), least)));
        }
    }
    let mut fixed = Vec::new();
    for p in pkg.parts() {
        if !p.name.starts_with("/xl/pivotTables/pivotTable") {
            continue;
        }
        let xml = String::from_utf8_lossy(&p.data);
        let name = xml
            .split_once("pivotTableDefinition ")
            .and_then(|(_, tag)| attr(tag, "name"));
        let Some(least) = (named.iter().filter(|(n, _)| Some(n.as_str()) == name))
            .map(|(_, v)| *v)
            .max()
        else {
            continue;
        };
        fixed.extend(raised(&xml, least).map(|x| (p.name.clone(), x)));
        for r in pkg.relationships(&p.name).unwrap_or_default() {
            let cache = bo_opc::resolve_target(&p.name, &r.target);
            if let Some(c) = pkg.part(&cache) {
                let xml = String::from_utf8_lossy(&c.data);
                fixed.extend(raised(&xml, least).map(|x| (cache, x)));
            }
        }
    }
    for (name, xml) in fixed {
        pkg.put_part(&name, xml.into_bytes());
    }
}

/// The value of attribute `name` of the start tag that `tag` begins in.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let tag = &tag[..tag.find('>')?];
    let key = format!("{name}=\"");
    let at = (tag.match_indices(&key).map(|(i, _)| i))
        .find(|&i| i == 0 || tag[..i].ends_with(char::is_whitespace))?;
    let rest = &tag[at + key.len()..];
    Some(&rest[..rest.find('"')?])
}

/// `xml` with the versions of its root element below `least` raised to [`VERSION`].
fn raised(xml: &str, least: u32) -> Option<String> {
    let mut out = xml.to_owned();
    for name in ["createdVersion", "updatedVersion", "refreshedVersion"] {
        let key = format!(" {name}=\"");
        let Some(at) = out.find(&key).map(|i| i + key.len()) else {
            continue;
        };
        let end = at + out[at..].find('"')?;
        if out[at..end].parse::<u32>().is_ok_and(|v| v < least) {
            out.replace_range(at..end, VERSION);
        }
    }
    (out != xml).then_some(out)
}

/// [MS-XLSX] 2.3.5: the `x15:slicerCaches` extension has its own identifier.
fn slicer_caches(xml: &str) -> Option<String> {
    let old =
        format!("<ext uri=\"{OLD_TABLE_SLICER_CACHES}\" xmlns:x15=\"{NS_X15}\"><x15:slicerCaches");
    xml.contains(&old).then(|| {
        xml.replace(
            &old,
            &old.replace(OLD_TABLE_SLICER_CACHES, EXT_WB_TABLE_SLICER_CACHES),
        )
    })
}

/// The formats of slicer styles come before the styles, those of timeline styles are a list of
/// their own (`x15:dxfs`); both kinds were in one list after the styles.
fn frame_styles(xml: &str) -> Option<String> {
    let dxfs = ext_range(xml, EXT_DXFS)?;
    let before = &xml[..dxfs.start];
    if !before.contains("<x14:slicerStyles") && !before.contains(EXT_TIMELINE_STYLES) {
        return None;
    }
    let list = &xml[dxfs.clone()];
    let start = before.rfind("<extLst>")? + "<extLst>".len();
    let timeline = xml.contains(EXT_TIMELINE_STYLES) && !xml.contains(EXT_TIMELINE_DXFS);
    // The numbers of the formats stay right when the timeline styles get the whole list.
    let own = timeline.then(|| {
        list.replace(EXT_DXFS, EXT_TIMELINE_DXFS)
            .replace("x14:dxfs", "x15:dxfs")
            .replace(
                &format!("xmlns:x14=\"{}\"", crate::slicer::NS_X14),
                &format!("xmlns:x15=\"{X15_NS}\""),
            )
    });
    Some(format!(
        "{}{list}{}{}{}",
        &xml[..start],
        own.unwrap_or_default(),
        &xml[start..dxfs.start],
        &xml[dxfs.end..]
    ))
}

/// §21.2.2.203 surfaceChart: a contour chart has three axes and is seen from above.
fn surface(xml: &str) -> Option<String> {
    const END: &str = "<c:axId val=\"50020\"/></c:surfaceChart>";
    if !xml.contains(END) || xml.contains("<c:serAx>") {
        return None;
    }
    let after = xml.rfind("</c:valAx>")? + "</c:valAx>".len();
    let out = format!("{}{SER_AXIS}{}", &xml[..after], &xml[after..]);
    let out = out.replace(
        END,
        &format!("<c:axId val=\"50020\"/>{SER_AXIS_ID}</c:surfaceChart>"),
    );
    Some(if out.contains("<c:view3D>") {
        out
    } else {
        out.replacen("<c:plotArea>", &format!("{SURFACE_VIEW}<c:plotArea>"), 1)
    })
}

/// §18.10.1.9 calculatedItems: the shared item of each is marked (`@f`).
fn calculated_items(xml: &str) -> Option<String> {
    const REF: &str = "<reference field=\"";
    let mut out = xml.to_owned();
    let list = &xml[xml.find("<calculatedItems")?..];
    for r in list.split(REF).skip(1) {
        let field: usize = r.split('"').next()?.parse().ok()?;
        let x = &r[r.find("<x v=\"")? + 6..];
        let item: usize = x.split('"').next()?.parse().ok()?;
        let start = out.match_indices("<cacheField ").nth(field)?.0;
        let end = start + out[start..].find("</cacheField>")?;
        let items = start + out[start..end].find("<sharedItems")?;
        // Every item is one empty element, after the end of the list's own tag.
        let first = items + out[items..end].find('>')? + 1;
        let (at, _) = out[first..end].match_indices("/>").nth(item)?;
        let tag = out[first..first + at].rfind('<')? + first;
        if !out[tag..first + at].contains(" f=\"") {
            out.insert_str(first + at, " f=\"1\"");
        }
    }
    (out != xml).then_some(out)
}

/// §18.10.1.45 items: those of a page field end with the default subtotal, as on the other axes.
fn page_items(xml: &str) -> Option<String> {
    let mut out = String::with_capacity(xml.len() + 32);
    let mut rest = xml;
    while let Some(at) = rest.find("<pivotField ") {
        let end = at + rest[at..].find('>')? + 1;
        let tag = &rest[at..end];
        out.push_str(&rest[..end]);
        rest = &rest[end..];
        let items = rest.strip_prefix("<items count=\"");
        if !tag.contains("axis=\"axisPage\"") || tag.contains("ubtotal=\"") {
            continue;
        }
        let Some((count, after)) = items.and_then(|i| i.split_once("\">")) else {
            continue;
        };
        let (Ok(n), Some(close)) = (count.parse::<usize>(), after.find("</items>")) else {
            continue;
        };
        if after[..close].contains(" t=\"") {
            continue;
        }
        out.push_str(&format!(
            "<items count=\"{}\">{}<item t=\"default\"/>",
            n + 1,
            &after[..close]
        ));
        rest = &after[close..];
    }
    out.push_str(rest);
    (out != xml).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calculated_item_is_marked_in_its_field() {
        let xml = "<cacheField name=\"a\"><sharedItems count=\"1\"><s v=\"x\"/></sharedItems></cacheField><cacheField name=\"b\"><sharedItems count=\"2\"><s v=\"x\"/><s v=\"y\"/></sharedItems></cacheField><calculatedItems count=\"1\"><calculatedItem formula=\"x\"><reference field=\"1\" count=\"1\"><x v=\"1\"/></reference></calculatedItem></calculatedItems>";
        let out = calculated_items(xml).unwrap();
        assert!(out.contains("<s v=\"x\"/><s v=\"y\" f=\"1\"/>"), "{out}");
        assert_eq!(calculated_items(&out), None);
    }

    #[test]
    fn a_page_field_gets_its_default_item() {
        let xml = "<pivotField axis=\"axisRow\"><items count=\"1\"><item x=\"0\"/></items></pivotField><pivotField axis=\"axisPage\" showAll=\"0\"><items count=\"1\"><item x=\"0\"/></items></pivotField><pivotField/>";
        let out = page_items(xml).unwrap();
        assert!(out.contains(
            "showAll=\"0\"><items count=\"2\"><item x=\"0\"/><item t=\"default\"/></items>"
        ));
        assert!(out.starts_with(&xml[..60]) && out.ends_with("<pivotField/>"));
        assert_eq!(page_items(&out), None);
    }

    #[test]
    fn formats_come_before_the_frame_styles() {
        let ext = |uri: &str, x: &str, body: &str| format!("<ext uri=\"{uri}\" {x}>{body}</ext>");
        let x14 = format!("xmlns:x14=\"{}\"", crate::slicer::NS_X14);
        let list = ext(EXT_DXFS, &x14, "<x14:dxfs count=\"1\"><dxf/></x14:dxfs>");
        let styles = ext("{a}", &x14, "<x14:slicerStyles/>")
            + &ext(
                EXT_TIMELINE_STYLES,
                "xmlns:x15=\"y\"",
                "<x15:timelineStyles/>",
            );
        let out = frame_styles(&format!("<extLst>{styles}{list}</extLst>")).unwrap();
        assert!(out.starts_with(&format!("<extLst>{list}<ext uri=\"{EXT_TIMELINE_DXFS}\"")));
        assert!(
            out.ends_with(&format!("</x15:dxfs></ext>{styles}</extLst>")),
            "{out}"
        );
        assert_eq!(frame_styles(&out), None);
    }

    #[test]
    fn a_contour_chart_gets_its_series_axis() {
        let xml = "<c:plotArea><c:surfaceChart><c:axId val=\"50010\"/><c:axId val=\"50020\"/></c:surfaceChart><c:catAx></c:catAx><c:valAx></c:valAx></c:plotArea>";
        let out = surface(xml).unwrap();
        assert_eq!(out.matches("50030").count(), 2);
        assert!(out.contains("<c:view3D>") && out.contains("</c:valAx><c:serAx>"));
        assert_eq!(surface(&out), None);
    }
}
