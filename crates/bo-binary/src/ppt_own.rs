//! What a shape of a `.ppt` says of itself in newer terms: its `metroBlob` ([MS-ODRAW]
//! §2.3.2.12) is a small package with the `p:sp` element the older records were made from.
//! The records have no place for the indents of paragraphs that a shape sets itself, and know
//! some presets only by their points; the reference application takes both from there.

use crate::ppt_draw::{PptRichText, Props, METRO_BLOB};
use bo_opc::{Limits, Package};

/// Gives the paragraphs of `text` the indents of the element in the `metroBlob`. Nothing is
/// taken when its paragraphs are not as long as those of the records: a program that does not
/// know it changed the text. (The letters cannot be compared: they are written as `_`.)
pub(crate) fn indents(blob: &[u8], text: &mut PptRichText) {
    let Some(xml) = element(blob) else {
        return;
    };
    let own: Vec<&str> = paragraphs(&xml);
    let same = own.len() == text.paragraphs.len()
        && own.iter().zip(&text.paragraphs).all(|(x, p)| {
            let told: usize = p.runs.iter().map(|r| r.text.encode_utf16().count()).sum();
            length(x) == told
        });
    if !same {
        return;
    }
    for (x, p) in own.iter().zip(&mut text.paragraphs) {
        // ECMA-376 Part 1, §21.1.2.2.7 pPr@marL and @indent.
        let Some(tag) = x.split_once("<a:pPr").and_then(|(_, r)| r.split_once('>')) else {
            continue;
        };
        let value = |name: &str| {
            let (_, r) = tag.0.split_once(&format!(" {name}=\""))?;
            r.split_once('"')?.0.parse::<i64>().ok()
        };
        if let Some(v) = value("marL").filter(|v| (0..=51_206_400).contains(v)) {
            p.margin_left = Some(v);
        }
        if let Some(v) = value("indent").filter(|v| v.abs() <= 51_206_400) {
            p.indent = Some(v);
        }
    }
}

/// The preset a shape known by its points (pVertices, §2.3.6.7: an array, so a complex property)
/// was made from.
pub(crate) fn shape_preset(props: &Props) -> Option<(String, Vec<(String, i64)>)> {
    props.complex(0x0145)?;
    preset(props.complex(METRO_BLOB)?)
}

/// The preset geometry of the element (ECMA-376 Part 1, §20.1.9.18 prstGeom) with its adjust
/// values (§20.1.9.11 gd, always `val` and a number).
pub(crate) fn preset(blob: &[u8]) -> Option<(String, Vec<(String, i64)>)> {
    let xml = element(blob)?;
    let value = |tag: &str, name: &str| -> Option<String> {
        let (_, r) = tag.split_once(&format!(" {name}=\""))?;
        Some(r.split_once('"')?.0.to_owned())
    };
    let (_, own) = xml.split_once("<a:prstGeom")?;
    let (tag, inside) = own.split_once('>')?;
    let guides = if tag.ends_with('/') {
        ""
    } else {
        inside.split_once("</a:prstGeom>")?.0
    };
    let adjust = guides
        .split("<a:gd")
        .skip(1)
        .filter_map(|g| {
            let v = value(g, "fmla")?;
            Some((
                value(g, "name")?,
                v.strip_prefix("val ")?.trim().parse().ok()?,
            ))
        })
        .collect();
    Some((value(tag, "prst")?, adjust))
}

/// The package of a picture that was made for readers without the object it stands for: a shape,
/// a diagram or ink (the copy of a plain picture says nothing new).
pub(crate) fn stands_for(props: &Props) -> Option<Vec<u8>> {
    let blob = props.complex(METRO_BLOB)?;
    let pkg = Package::read_parts(blob, &Limits::default(), |n| n == "/_rels/.rels").ok()?;
    pkg.relationships("/")
        .ok()?
        .iter()
        .any(|r| {
            matches!(
                r.rel_type.rsplit('/').next(),
                Some("shapeXml" | "graphicFrameDoc" | "inkXml")
            )
        })
        .then(|| blob.to_vec())
}

/// The `p:sp` of the package.
fn element(blob: &[u8]) -> Option<String> {
    let limits = Limits {
        max_total_size: 16 << 20,
        ..Limits::default()
    };
    let pkg = Package::read(blob, &limits).ok()?;
    let rels = pkg.relationships("/").ok()?;
    let rel = rels
        .iter()
        .find(|r| r.rel_type.rsplit('/').next() == Some("shapeXml"))?;
    let part = pkg.part(&bo_opc::resolve_target("/", &rel.target))?;
    String::from_utf8(part.data.clone()).ok()
}

/// The `a:p` elements.
fn paragraphs(xml: &str) -> Vec<&str> {
    xml.split("</a:p>")
        .filter_map(|x| {
            let at = x.rfind("<a:p>").max(x.rfind("<a:p "))?;
            x.get(at..)
        })
        .collect()
}

/// Characters (UTF-16) of a paragraph.
fn length(xml: &str) -> usize {
    // §21.1.2.2.1 br: one character.
    let mut n = xml.matches("<a:br").count();
    for piece in xml.split("<a:t").skip(1) {
        // `<a:t>` or `<a:t xml:space=…>`, not `<a:tab…>`.
        if let Some((tag, rest)) = piece.split_once('>') {
            if tag.is_empty() || tag.starts_with(' ') {
                let mut entity = false;
                for c in rest.split('<').next().unwrap_or_default().chars() {
                    // `&amp;` stands for one.
                    match (entity, c) {
                        (false, '&') => entity = true,
                        (true, ';') => {
                            entity = false;
                            n += 1;
                        }
                        (true, _) => {}
                        (false, c) => n += c.len_utf16(),
                    }
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppt::TextKind;
    use crate::ppt_draw::{PptParagraph, PptRun};

    fn blob(paragraphs: &str) -> Vec<u8> {
        let mut p = Package::new();
        p.add_part(
            "/drs/shapexml.xml",
            "application/vnd.ms-office.DrsShape+xml",
            format!(r#"<p:sp xmlns:p="p" xmlns:a="a"><p:txBody>{paragraphs}</p:txBody></p:sp>"#)
                .into_bytes(),
        )
        .unwrap();
        p.put_part(
            "/_rels/.rels",
            br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/shapeXml" Target="drs/shapexml.xml"/></Relationships>"#.to_vec(),
        );
        p.write().unwrap()
    }

    fn text(lines: &[&str]) -> PptRichText {
        PptRichText {
            kind: TextKind::Other,
            paragraphs: lines
                .iter()
                .map(|l| PptParagraph {
                    runs: vec![PptRun {
                        text: (*l).to_owned(),
                        ..PptRun::default()
                    }],
                    ..PptParagraph::default()
                })
                .collect(),
        }
    }

    const XML: &str = r#"<a:p xmlns:a="a"><a:pPr marL="342900" lvl="0" indent="-342900"><a:buAutoNum type="arabicPeriod"/></a:pPr><a:r><a:t>___ &amp; </a:t></a:r><a:r><a:t>___</a:t></a:r></a:p><a:p><a:r><a:t>__ __</a:t></a:r></a:p>"#;

    #[test]
    fn the_indents_of_the_shape_itself_are_taken() {
        let mut t = text(&["one & two", "three"]);
        indents(&blob(XML), &mut t);
        let of = |i: usize| (t.paragraphs[i].margin_left, t.paragraphs[i].indent);
        assert_eq!(of(0), (Some(342_900), Some(-342_900)));
        assert_eq!(of(1), (None, None));
    }

    #[test]
    fn the_preset_of_the_shape_itself_is_taken() {
        let of = |geometry: &str| preset(&blob(geometry));
        assert_eq!(
            of(
                r#"<a:prstGeom prst="star5"><a:avLst><a:gd name="adj" fmla="val 30000"/></a:avLst></a:prstGeom>"#
            ),
            Some(("star5".to_owned(), vec![("adj".to_owned(), 30_000)]))
        );
        assert_eq!(
            of(r#"<a:prstGeom prst="heart"/>"#),
            Some(("heart".to_owned(), Vec::new()))
        );
        assert_eq!(of("<a:custGeom/>"), None);

        // From the properties as they are read from the file: only a shape known by its points.
        let mut props = Props::default();
        props.set_complex(METRO_BLOB, blob(r#"<a:prstGeom prst="heart"/>"#));
        assert_eq!(shape_preset(&props), None);
        props.set_complex(0x0145, vec![0; 6]);
        assert_eq!(shape_preset(&props), Some(("heart".to_owned(), Vec::new())));
    }

    #[test]
    fn a_changed_text_keeps_what_the_records_say() {
        for lines in [&["one & 2", "three"][..], &["one & two"][..]] {
            let mut t = text(lines);
            indents(&blob(XML), &mut t);
            assert_eq!(t.paragraphs[0].margin_left, None);
        }
        let mut t = text(&["x"]);
        indents(b"PK no package", &mut t);
        assert_eq!(t, text(&["x"]));
    }
}
