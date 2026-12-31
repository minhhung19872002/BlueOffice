//! What a file no longer holds must not stay in its package: a picture, chart or object that was
//! deleted would go along with the file unseen. [`as_read`] looks at the package as it was read,
//! [`drop_unused`] at the one to be saved: relationships to content (ECMA-376 Part 2,
//! §9.3) whose id the markup named and names no more go, and so do the parts that nothing leads
//! to any more. What was unused already when the file was read stays as it is (ADR-0005).

use crate::rels::rels_part_name;
use crate::{resolve_target, Package, Part, Relationship, Result, TargetMode};
use bo_model::as_read::AsRead;
use std::collections::{BTreeSet, HashSet};

/// Relationship types (their last segment) whose id stands in the markup where the content is.
/// All others, such as styles and settings, need no mention.
const CONTENT: &[&str] = &[
    "image",
    "hdphoto",
    "chart",
    "chartEx",
    "diagramData",
    "diagramLayout",
    "diagramQuickStyle",
    "diagramColors",
    "diagramDrawing",
    "oleObject",
    "package",
    "control",
    "video",
    "audio",
    "media",
    "customXml",
    "aFChunk",
    "header",
    "footer",
    "hyperlink",
    "font",
    "tags",
    "model3d",
    "vmlDrawing",
    "drawing",
    "chartUserShapes",
    "ctrlProp",
    "externalLink",
    "pivotCacheDefinition",
    "slicer",
    "slicerCache",
    "timeline",
    "timelineCache",
];
const CONTENT_TYPES: &str = "/[Content_Types].xml";
const RELS_DIR: &str = "/_rels/";

fn kind(r: &Relationship) -> &str {
    r.rel_type.rsplit('/').next().unwrap_or_default()
}

/// The part a relationships part belongs to.
fn owner(name: &str) -> Option<String> {
    let (dir, file) = name.rsplit_once(RELS_DIR)?;
    Some(format!("{dir}/{}", file.strip_suffix(".rels")?))
}

/// Those of `ids` that are the value of an attribute in `xml`.
fn named(xml: &[u8], ids: &BTreeSet<&str>, out: &mut HashSet<String>) {
    let longest = ids.iter().map(|i| i.len()).max().unwrap_or(0);
    let mut i = 0;
    while let Some(at) = xml[i..].iter().position(|b| *b == b'=') {
        i += at + 1;
        while xml.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        let Some(quote) = xml.get(i).filter(|b| matches!(b, b'"' | b'\'')) else {
            continue;
        };
        let value = &xml[i + 1..xml.len().min(i + 2 + longest)];
        let end = value.iter().position(|b| b == quote);
        let id = end.and_then(|e| std::str::from_utf8(&value[..e]).ok());
        if let Some(id) = id.filter(|id| ids.contains(id)) {
            out.insert(id.to_owned());
        }
    }
}

/// Ids of the relationships `rels` of part `p` that its markup names; `None` when it cannot be
/// told.
fn used(pkg: &Package, p: &Part, rels: &[Relationship]) -> Option<HashSet<String>> {
    // UTF-16, which only other programs write.
    if p.data.starts_with(&[0xFF, 0xFE]) || p.data.starts_with(&[0xFE, 0xFF]) {
        return None;
    }
    let ids: BTreeSet<&str> = rels.iter().map(|r| r.id.as_str()).collect();
    let mut out = HashSet::new();
    named(&p.data, &ids, &mut out);
    // Presentations name the shapes of a VML drawing and not the drawing (ECMA-376 Part 1,
    // §19.3.2.4 oleObj `spid`).
    if memchr::memmem::find(&p.data, b" spid=").is_some() {
        let vml = rels.iter().filter(|r| kind(r) == "vmlDrawing");
        out.extend(vml.map(|r| r.id.clone()));
    }
    // The drawing of a diagram is named by its data ([MS-ODRAWXML] 2.6.1.2 dataModelExt).
    let drawings: BTreeSet<&str> = (rels.iter())
        .filter(|r| kind(r) == "diagramDrawing")
        .map(|r| r.id.as_str())
        .collect();
    if !drawings.is_empty() {
        let data: Vec<String> = (rels.iter())
            .filter(|r| kind(r) == "diagramData" && out.contains(&r.id))
            .map(|r| resolve_target(&p.name, &r.target))
            .collect();
        for d in data.iter().filter_map(|n| pkg.part(n)) {
            named(&d.data, &drawings, &mut out);
        }
    }
    Some(out)
}

/// Lower-case names of the parts relationships lead to from the package on.
fn reached(pkg: &Package) -> Result<BTreeSet<String>> {
    reached_without(pkg, &HashSet::new())
}

/// [`reached`] without the relationships `skip`: lower-case part name and id.
fn reached_without(pkg: &Package, skip: &HashSet<(String, String)>) -> Result<BTreeSet<String>> {
    let mut seen = BTreeSet::new();
    let mut next = vec!["/".to_owned()];
    while let Some(from) = next.pop() {
        for r in pkg.relationships(&from)? {
            if r.mode == TargetMode::External
                || skip.contains(&(from.to_ascii_lowercase(), r.id.clone()))
            {
                continue;
            }
            let target = r.target.split('#').next().unwrap_or_default();
            let name = resolve_target(&from, target);
            if pkg.part(&name).is_some() && seen.insert(name.to_ascii_lowercase()) {
                next.push(name);
            }
        }
    }
    Ok(seen)
}

/// A part that is in the package for its own sake: the content types, and relationships as long
/// as their part is there.
fn alone(reached: &BTreeSet<String>, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let of = owner(&name).unwrap_or_else(|| name.clone());
    name != CONTENT_TYPES.to_ascii_lowercase() && of != "/" && !reached.contains(&of)
}

/// A relationship of `part` as [`AsRead`] keeps it. Sheets are numbered anew when a workbook is
/// saved, so they are all the same part here.
fn row(part: &str, r: &Relationship) -> (String, String, String) {
    let name = part.to_ascii_lowercase();
    let sheets = ["/worksheets/", "/chartsheets/"];
    let of = (sheets.iter().find_map(|s| Some(name.find(s)? + s.len())))
        .map_or(name.as_str(), |end| &name[..end])
        .to_owned();
    let target = match r.mode {
        TargetMode::External => r.target.clone(),
        TargetMode::Internal => resolve_target(part, &r.target).to_ascii_lowercase(),
    };
    (of, r.id.clone(), target)
}

/// What `pkg`, just read, has unused.
#[must_use]
pub fn as_read(pkg: &Package) -> AsRead {
    look(pkg).unwrap_or_else(|_| AsRead {
        unfollowed: true,
        ..AsRead::default()
    })
}

fn look(pkg: &Package) -> Result<AsRead> {
    let mut out = AsRead::default();
    let mut skip = HashSet::new();
    for p in pkg.parts() {
        let Some(p) = owner(&p.name).and_then(|n| pkg.part(&n)) else {
            continue;
        };
        let rels = pkg.relationships(&p.name)?;
        let named = used(pkg, p, &rels);
        for r in rels.iter().filter(|r| CONTENT.contains(&kind(r))) {
            if !named.as_ref().is_some_and(|n| n.contains(&r.id)) {
                out.unnamed.insert(row(&p.name, r));
                if named.is_some() && kind(r) != "customXml" && !names_no_cache(&p.name, r) {
                    skip.insert((p.name.to_ascii_lowercase(), r.id.clone()));
                }
            } else if kind(r) == "customXml" {
                // Ink ([MS-ODRAWXML] 2.1.4). Data parts (ECMA-376 Part 1, §15.2.5) have this
                // type too and are never named.
                out.ink.insert(row(&p.name, r));
            }
        }
    }
    let reached = reached(pkg)?;
    out.stray = (pkg.parts().iter())
        .filter(|p| alone(&reached, &p.name))
        .map(|p| p.name.to_ascii_lowercase())
        .collect();
    let used = reached_without(pkg, &skip)?;
    out.unused = (pkg.parts().iter())
        .filter(|p| owner(&p.name).is_none() && alone(&used, &p.name))
        .map(|p| p.name.clone())
        .collect();
    Ok(out)
}

/// A pivot table does not name its cache (§18.10.1.73).
fn names_no_cache(part: &str, r: &Relationship) -> bool {
    kind(r) == "pivotCacheDefinition" && part.contains("/pivotTables/")
}

/// Leave out of `pkg` also what was unused when it was read ([`AsRead::unused`]).
pub fn drop_all_unused(pkg: &mut Package) -> Result<()> {
    drop_unused(&AsRead::default(), pkg)
}

/// Leave out of `pkg`, ready to be saved, what it no longer uses.
pub fn drop_unused(before: &AsRead, pkg: &mut Package) -> Result<()> {
    if before.unfollowed {
        return Ok(());
    }
    let owners: Vec<String> = pkg.parts().iter().filter_map(|p| owner(&p.name)).collect();
    for name in owners {
        let Some(p) = pkg.part(&name) else { continue };
        let rels = pkg.relationships(&name)?;
        let Some(named) = used(pkg, p, &rels) else {
            continue;
        };
        let kept: Vec<Relationship> = (rels.iter())
            .filter(|r| {
                !CONTENT.contains(&kind(r))
                    || named.contains(&r.id)
                    || before.unnamed.contains(&row(&name, r))
                    || (kind(r) == "customXml" && !before.ink.contains(&row(&name, r)))
                    || names_no_cache(&name, r)
            })
            .cloned()
            .collect();
        if kept.len() == rels.len() {
            continue;
        }
        if kept.is_empty() {
            pkg.remove_part(&rels_part_name(&name));
        } else {
            pkg.set_relationships(&name, &kept);
        }
    }
    let reached = reached(pkg)?;
    let gone: Vec<String> = (pkg.parts().iter())
        .filter(|p| alone(&reached, &p.name))
        .filter(|p| !before.stray.contains(&p.name.to_ascii_lowercase()))
        .map(|p| p.name.clone())
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    for name in &gone {
        pkg.remove_part(name);
    }
    let mut types = pkg.content_types()?;
    types
        .overrides
        .retain(|(n, _)| !gone.iter().any(|g| g.eq_ignore_ascii_case(n)));
    pkg.set_content_types(&types);
    Ok(())
}

/// Whether the package has a picture of its first page (ECMA-376 Part 2, §13.2.4).
#[must_use]
pub fn has_preview(pkg: &Package) -> bool {
    (pkg.relationships("/")).is_ok_and(|l| l.iter().any(|r| kind(r) == "thumbnail"))
}

/// Leave the preview out: it shows what was there before. Its part goes in [`drop_unused`].
pub fn drop_preview(pkg: &mut Package) -> Result<()> {
    let mut rels = pkg.relationships("/")?;
    rels.retain(|r| kind(r) != "thumbnail");
    pkg.set_relationships("/", &rels);
    Ok(())
}

/// The extended properties (ECMA-376 Part 1, §22.2) and the range of element `local` in them.
fn listed(pkg: &Package, local: &str) -> Option<(String, String, std::ops::Range<usize>)> {
    let rels = pkg.relationships("/").ok()?;
    let r = rels.iter().find(|r| kind(r) == "extended-properties")?;
    let name = resolve_target("/", &r.target);
    let xml = String::from_utf8(pkg.part(&name)?.data.clone()).ok()?;
    let open = xml.find(local)?;
    let from = xml[..open].rfind('<')?;
    let close = xml.rfind(local).filter(|c| *c > open)?;
    let to = close + xml[close..].find('>')? + 1;
    Some((name, xml, from..to))
}

/// The `TitlesOfParts` of the extended properties as they stand in the file (§22.2.2.24).
#[must_use]
pub fn titles(pkg: &Package) -> Option<String> {
    let (_, xml, at) = listed(pkg, "TitlesOfParts")?;
    Some(xml[at].to_owned())
}

/// Leave out the titles of slides or sheets and their counts (§22.2.2.24, §22.2.2.8): they are
/// those of what was there before.
pub fn drop_titles(pkg: &mut Package) {
    for local in ["TitlesOfParts", "HeadingPairs"] {
        if let Some((name, mut xml, at)) = listed(pkg, local) {
            xml.replace_range(at, "");
            pkg.put_part(&name, xml.into_bytes());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

    fn rels(list: &[(&str, &str, &str)]) -> Vec<Relationship> {
        (list.iter())
            .map(|(id, kind, target)| Relationship {
                id: (*id).into(),
                rel_type: format!("{REL}{kind}"),
                target: (*target).into(),
                mode: if target.starts_with("http") {
                    TargetMode::External
                } else {
                    TargetMode::Internal
                },
            })
            .collect()
    }

    fn sample() -> Package {
        let mut p = Package::new();
        let doc =
            "<d><i r:embed=\"rId1\"/><c r:id = 'rId2'/><g r:dm=\"rId3\"/><h r:id=\"rId7\"/></d>";
        p.put_part("/w/doc.xml", doc.into());
        p.set_relationships("/", &rels(&[("rId1", "officeDocument", "w/doc.xml")]));
        p.set_relationships(
            "/w/doc.xml",
            &rels(&[
                ("rId1", "image", "media/a.png"),
                ("rId2", "chart", "charts/c.xml"),
                ("rId3", "diagramData", "diagrams/data.xml"),
                ("rId4", "diagramDrawing", "diagrams/drawing.xml"),
                ("rId5", "styles", "styles.xml"),
                ("rId6", "image", "media/never.png"),
                ("rId7", "hyperlink", "https://example.com/"),
            ]),
        );
        p.set_relationships(
            "/w/charts/c.xml",
            &rels(&[("rId1", "package", "../embeddings/b.xlsx")]),
        );
        p.add_part("/w/charts/c.xml", "chart", b"<c r:id=\"rId1\"/>".to_vec())
            .unwrap();
        p.put_part("/w/diagrams/data.xml", b"<x relId=\"rId4\"/>".to_vec());
        for n in [
            "/w/diagrams/drawing.xml",
            "/w/media/a.png",
            "/w/media/never.png",
            "/w/embeddings/b.xlsx",
            "/w/styles.xml",
            "/odd/blob.bin",
        ] {
            p.put_part(n, b"x".to_vec());
        }
        p
    }

    fn names(p: &Package) -> Vec<&str> {
        p.parts().iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn a_package_as_read_keeps_everything() {
        let read = sample();
        let mut p = sample();
        drop_unused(&as_read(&read), &mut p).unwrap();
        assert_eq!(names(&p), names(&read));
        for (a, b) in p.parts().iter().zip(read.parts()) {
            assert_eq!(a.data, b.data, "{}", a.name);
        }
    }

    #[test]
    fn deleted_content_goes_with_all_its_parts() {
        let links = as_read(&sample());
        let mut p = sample();
        p.put_part("/w/doc.xml", b"<d>rId1 rId2</d>".to_vec());
        drop_unused(&links, &mut p).unwrap();
        assert_eq!(
            names(&p),
            [
                CONTENT_TYPES,
                "/w/doc.xml",
                "/_rels/.rels",
                "/w/_rels/doc.xml.rels",
                // These were unused or unknown before.
                "/w/media/never.png",
                "/w/styles.xml",
                "/odd/blob.bin",
            ]
        );
        let left = p.relationships("/w/doc.xml").unwrap();
        let ids: Vec<&str> = left.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["rId5", "rId6"]);
        assert_eq!(p.content_types().unwrap().overrides.len(), 0);
    }

    #[test]
    fn data_parts_stay_and_deleted_ink_goes() {
        let ink = rels(&[("rId1", "customXml", "ink/ink1.xml")]);
        let mut read = Package::new();
        read.put_part("/w/doc.xml", b"<d r:id=\"rId1\"/>".to_vec());
        read.put_part("/w/ink/ink1.xml", b"x".to_vec());
        read.set_relationships("/", &rels(&[("rId1", "officeDocument", "w/doc.xml")]));
        read.set_relationships("/w/doc.xml", &ink);
        let mut p = Package::read(&read.write().unwrap(), &crate::Limits::default()).unwrap();
        p.put_part("/w/doc.xml", b"<d/>".to_vec());
        p.put_part("/data/item1.xml", b"x".to_vec());
        let data = rels(&[("rId2", "customXml", "../data/item1.xml")]);
        p.set_relationships("/w/doc.xml", &[ink, data].concat());
        drop_unused(&as_read(&read), &mut p).unwrap();
        assert!(p.part("/w/ink/ink1.xml").is_none());
        assert!(p.part("/data/item1.xml").is_some());
    }

    #[test]
    fn one_of_several_goes_alone() {
        let links = as_read(&sample());
        let mut p = sample();
        let doc = "<d><i r:embed=\"rId1\"/><g r:dm=\"rId3\"/></d>";
        p.put_part("/w/doc.xml", doc.into());
        drop_unused(&links, &mut p).unwrap();
        assert!(p.part("/w/media/a.png").is_some() && p.part("/w/diagrams/drawing.xml").is_some());
        assert!(p.part("/w/charts/c.xml").is_none() && p.part("/w/embeddings/b.xlsx").is_none());
        assert!(p.part("/w/charts/_rels/c.xml.rels").is_none());
    }

    #[test]
    fn preview_and_titles_go() {
        let mut p = sample();
        let mut root = p.relationships("/").unwrap();
        root.extend(rels(&[
            ("rId8", "metadata/thumbnail", "docProps/thumbnail.jpeg"),
            ("rId9", "extended-properties", "docProps/app.xml"),
        ]));
        p.set_relationships("/", &root);
        p.put_part("/docProps/thumbnail.jpeg", b"x".to_vec());
        let app = "<P><A>1</A><HeadingPairs><v>2</v></HeadingPairs><TitlesOfParts><v>Old</v></TitlesOfParts></P>";
        p.put_part("/docProps/app.xml", app.into());
        assert!(has_preview(&p) && titles(&p).unwrap().contains("Old"));
        let before = as_read(&p);
        drop_preview(&mut p).unwrap();
        drop_titles(&mut p);
        drop_unused(&before, &mut p).unwrap();
        assert!(!has_preview(&p) && p.part("/docProps/thumbnail.jpeg").is_none());
        assert_eq!(
            p.part("/docProps/app.xml").unwrap().data,
            b"<P><A>1</A></P>"
        );
    }
}
