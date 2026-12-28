//! What a shape of a `.ppt` says of itself in newer terms: its `metroBlob` ([MS-ODRAW]
//! §2.3.2.12) is a small package with the `p:sp` element the older records were made from.
//! The records have no place for the indents of paragraphs that a shape sets itself, and know
//! some presets only by their points; the reference application takes both from there.

use crate::ppt_draw::{PptRichText, PptShape, Props, METRO_BLOB};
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

/// Where the object of a `metroBlob` is without its effects, when the records place it larger: they
/// have the box of all that is drawn, and `preciseEffectOffsets` of the package says by how much
/// each side of `anchor` (EMU: x, y, width, height) lies outside, in parts of the object's size.
/// `None`: nothing is told, or the object was moved since by a program that does not know it.
pub(crate) fn exact(blob: &[u8], anchor: [i64; 4]) -> Option<Exact> {
    let limits = Limits {
        max_total_size: 64 << 20,
        ..Limits::default()
    };
    let pkg = Package::read_parts(blob, &limits, |n| {
        n.ends_with(".xml") || n.ends_with(".rels")
    })
    .ok()?;
    let rels = pkg.relationships("/").ok()?;
    let part = |kinds: &[&str]| {
        let kind = |r: &&bo_opc::Relationship| {
            let name = r.rel_type.rsplit('/').next();
            name.is_some_and(|n| kinds.contains(&n))
        };
        let r = rels.iter().find(kind)?;
        let p = pkg.part(&bo_opc::resolve_target("/", &r.target))?;
        String::from_utf8(p.data.clone()).ok()
    };
    let told = part(&["downRev"])?;
    let number = |xml: &str, tag: &str, name: &str| {
        let own = xml.split(&format!("<a:{tag} ")).nth(1)?.split('>').next()?;
        let v = own.split(&format!("{name}=\"")).nth(1)?;
        v.split('"').next()?.parse::<i64>().ok()
    };
    let (_, sides) = told.split_once("<a:preciseEffectOffsets")?;
    #[allow(clippy::cast_precision_loss)]
    let side = |tag: &str| {
        let d = number(sides, tag, "d").filter(|d| *d > 0)?;
        Some(number(sides, tag, "n")? as f64 / d as f64)
    };
    let (l, t, r, b) = (side("l")?, side("t")?, side("r")?, side("b")?);
    let main = part(&["shapeXml", "pictureXml", "graphicFrameDoc", "inkXml"])?;
    let own = [
        number(&main, "off", "x")?,
        number(&main, "off", "y")?,
        number(&main, "ext", "cx")?,
        number(&main, "ext", "cy")?,
    ];
    // Two master units of 1/576 inch.
    let near = |a: f64, b: i64| (a - b as f64).abs() <= 3_200.0;
    let axis = |at: i64, size: i64, before: f64, after: f64, i: usize| {
        let whole = 1.0 + after - before;
        let len = size as f64 / whole;
        whole > 0.0 && near(len, own[i + 2]) && near(at as f64 - before * len, own[i])
    };
    let same = axis(anchor[0], anchor[2], l, r, 0) && axis(anchor[1], anchor[3], t, b, 1);
    same.then(|| Exact {
        frame: own,
        larger: !(0..4).all(|i| near(anchor[i] as f64, own[i])),
        parted: told.contains("fHybridRaster=\"1\""),
    })
}

/// What [`exact`] finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Exact {
    /// x, y, width, height in EMU.
    pub frame: [i64; 4],
    /// The box of the records differs from it.
    pub larger: bool,
    /// A shape kept as a group: a picture of it with its effects and a box with its text.
    pub parted: bool,
}

/// A shape kept as a group for readers without its effects, as one shape again: `parts`, its
/// picture and its text. `None`: it is an ordinary group.
pub(crate) fn whole(props: &Props, anchor: [i64; 4], parts: &[PptShape]) -> Option<PptShape> {
    let blob = props.complex(METRO_BLOB)?;
    let at = exact(blob, anchor).filter(|e| e.parted)?;
    let text = |s: &PptShape| s.text.as_ref().is_some_and(|t| !t.paragraphs.is_empty());
    let (texts, pictures): (Vec<_>, Vec<_>) = parts.iter().partition(|s| s.picture.is_none());
    if pictures.len() != 1 || texts.len() > 1 {
        return None;
    }
    let mut s = texts
        .iter()
        .find(|s| text(s))
        .or(pictures.first())
        .copied()?
        .clone();
    [s.x, s.y, s.cx, s.cy] = at.frame;
    s.stands_for = Some(blob.to_vec());
    Some(s)
}

/// The package of a picture that was made for readers without the object it stands for: a shape,
/// a diagram, ink or, when it has `effects` that are drawn into it, the picture itself (the copy
/// of a plain picture says nothing new).
pub(crate) fn stands_for(props: &Props, effects: bool) -> Option<Vec<u8>> {
    let blob = props.complex(METRO_BLOB)?;
    let pkg = Package::read_parts(blob, &Limits::default(), |n| n == "/_rels/.rels").ok()?;
    pkg.relationships("/")
        .ok()?
        .iter()
        .any(|r| {
            matches!(
                r.rel_type.rsplit('/').next(),
                Some("shapeXml" | "graphicFrameDoc" | "inkXml")
            ) || (effects && r.rel_type.ends_with("/pictureXml"))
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

    fn with_offsets(frame: [i64; 4], sides: [(i64, i64); 4], parted: bool) -> Vec<u8> {
        let mut p = Package::new();
        let [x, y, cx, cy] = frame;
        p.put_part(
            "/drs/shapexml.xml",
            format!(r#"<p:sp xmlns:p="p"><a:xfrm xmlns:a="a"><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm></p:sp>"#)
                .into_bytes(),
        );
        let sides: Vec<String> = ["l", "t", "r", "b"]
            .iter()
            .zip(sides)
            .map(|(k, (n, d))| format!(r#"<a:{k} n="{n}" d="{d}"/>"#))
            .collect();
        let sides = sides.concat();
        p.put_part(
            "/drs/downrev.xml",
            format!(r#"<a:downRevStg xmlns:a="a" fHybridRaster="{}"><a:preciseEffectOffsets>{sides}</a:preciseEffectOffsets></a:downRevStg>"#, u8::from(parted))
                .into_bytes(),
        );
        p.put_part(
            "/_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="x/downRev" Target="drs/downrev.xml"/><Relationship Id="rId1" Type="x/shapeXml" Target="drs/shapexml.xml"/></Relationships>"#.to_vec(),
        );
        p.write().unwrap()
    }

    fn emu(v: [i64; 4]) -> [i64; 4] {
        // top, left, right, bottom in master units.
        let [t, l, r, b] = v.map(|v| v * 914_400 / 576);
        [l, t, r - l, b - t]
    }

    // source: files the reference application wrote of our samples: the records' box, the place
    // and the offsets of a picture with a shadow and of ink whose box is 100 times too large.
    #[test]
    fn the_place_without_effects() {
        let frame = [4_572_000, 1_371_600, 2_743_200, 2_743_200];
        let d = 2_743_200;
        let sides = [(-115_887, d), (-128_587, d), (115_888, d), (103_188, d)];
        let b = with_offsets(frame, sides, false);
        let at = exact(&b, emu([783, 2807, 4681, 2657])).unwrap();
        assert_eq!((at.frame, at.larger, at.parted), (frame, true, false));
        // Moved since: the records say where it is.
        assert_eq!(exact(&b, emu([783, 2907, 4781, 2657])), None);

        let ink = [3_720_980, 1_346_080, 1_702_040, 355_601];
        let (w, h) = (1_702_040, 355_601);
        let sides = [
            (-99_892, w),
            (-175_666_280, h),
            (98_305, w),
            (175_310_919, h),
        ];
        let at = exact(
            &with_offsets(ink, sides, false),
            emu([-109_808, 2281, 3478, 111_504]),
        );
        assert_eq!(at.map(|e| e.frame), Some(ink));
        assert_eq!(exact(&blob("<a:p/>"), emu([0, 0, 9, 9])), None);
    }

    #[test]
    fn a_shape_kept_as_a_picture_and_its_text_is_one() {
        let frame = [914_400, 1_828_800, 2_743_200, 1_371_600];
        let sides = [-1, -1, 1, 1].map(|s| (s * 139_700, 0));
        let sides = [2_743_200, 1_371_600, 2_743_200, 1_371_600]
            .into_iter()
            .zip(sides)
            .map(|(d, (n, _))| (n, d))
            .collect::<Vec<_>>();
        let sides: [(i64, i64); 4] = sides.try_into().unwrap();
        let mut props = Props::default();
        let parts = [
            PptShape {
                picture: Some(0),
                ..PptShape::default()
            },
            PptShape {
                text: Some(text(&["Phát sáng"])),
                ..PptShape::default()
            },
        ];
        let anchor = emu([1064, 488, 2392, 2104]);
        assert_eq!(whole(&props, anchor, &parts), None);
        props.set_complex(METRO_BLOB, with_offsets(frame, sides, false));
        assert_eq!(whole(&props, anchor, &parts), None);
        props.set_complex(METRO_BLOB, with_offsets(frame, sides, true));
        let s = whole(&props, anchor, &parts).unwrap();
        assert_eq!([s.x, s.y, s.cx, s.cy], frame);
        assert_eq!(s.text, Some(text(&["Phát sáng"])));
        assert!(s.picture.is_none() && s.stands_for.is_some());
        // Without text: its picture, for when the shape cannot be used.
        assert_eq!(whole(&props, anchor, &parts[..1]).unwrap().picture, Some(0));
        assert_eq!(whole(&props, anchor, &[]), None);
    }
}
