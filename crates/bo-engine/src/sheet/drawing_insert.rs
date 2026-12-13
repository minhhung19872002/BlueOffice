//! Shapes and pictures inserted from the Insert tab (BlueSheet native, round 16): one `xdr:sp`
//! in a group (`xdr:grpSp`), the form [`bo_model::sheet::SheetShapeGroup`] keeps and the xlsx
//! writer places in the sheet's drawing part with relationships for its pictures.

/// File extension of picture `bytes` by their signature (PNG, JPEG, GIF, BMP).
pub(super) fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The `xdr:grpSp` of one shape `n`: preset geometry `geom` (ECMA-376 Part 1, §20.1.9.18
/// prstGeom), filled with picture part `picture` (§20.1.8.14 blipFill, the writer turns the
/// part name into a relationship) or with the theme's accent colour and its dark outline
/// (§20.1.8.54 solidFill, §20.1.2.2.24 ln), and `text` centred (§20.5.2.35 txBody). The
/// group's child extent equals its extent, so the shape fills the anchor.
pub(super) fn group_xml(
    n: u32,
    geom: &str,
    picture: Option<&str>,
    text: Option<&str>,
    is_picture: bool,
) -> String {
    let geom: String = geom.chars().filter(char::is_ascii_alphanumeric).collect();
    let geom = if geom.is_empty() {
        "rect".to_owned()
    } else {
        geom
    };
    let (cx, cy) = (1_000_000, 1_000_000);
    let fill = match picture {
        Some(p) => format!(
            r#"<a:blipFill><a:blip r:embed="{}"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#,
            esc(p)
        ),
        None => r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln w="12700"><a:solidFill><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:solidFill></a:ln>"#.to_owned(),
    };
    let name = if is_picture { "Picture" } else { "Shape" };
    let body = match text.filter(|t| !t.is_empty()) {
        Some(t) => format!(
            r#"<xdr:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-US" sz="1100"><a:solidFill><a:schemeClr val="lt1"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p></xdr:txBody>"#,
            esc(t)
        ),
        None => String::new(),
    };
    format!(
        r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="{g}" name="Group {n}"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/><a:chOff x="0" y="0"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></xdr:grpSpPr><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{s}" name="{name} {n}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{fill}</xdr:spPr>{body}</xdr:sp></xdr:grpSp>"#,
        g = 2 * n,
        s = 2 * n + 1,
    )
}

/// A shape read from another format, for [`shapes_xml`].
pub(super) struct ShapeSpec<'a> {
    /// Preset geometry (§20.1.9.18).
    pub geom: &'a str,
    /// Paragraphs separated by `\n`.
    pub text: &'a str,
    /// Fill `RRGGBB` / `none`; `None`: the theme's accent colour.
    pub fill: Option<&'a str>,
    /// Line `RRGGBB` / `none`; `None`: the accent colour's dark outline.
    pub line: Option<&'a str>,
    /// `cNvPr@name`.
    pub name: Option<&'a str>,
    /// `cNvPr@descr`.
    pub descr: Option<&'a str>,
    /// Box as fractions of the group: left, top, right, bottom.
    pub bounds: [f64; 4],
}

/// The `xdr:grpSp` of shape `n` read from another format: preset geometry (§20.1.9.18),
/// text paragraphs (§20.5.2.35 txBody), fill and line (§20.1.8.54 / §20.1.2.2.24), name and
/// alternative text (§20.1.2.2.8 cNvPr).
pub(super) fn shape_xml(
    n: u32,
    geom: &str,
    text: &str,
    fill: Option<&str>,
    line: Option<&str>,
    name: Option<&str>,
    descr: Option<&str>,
) -> String {
    shapes_xml(
        n,
        &[ShapeSpec {
            geom,
            text,
            fill,
            line,
            name,
            descr,
            bounds: [0.0, 0.0, 1.0, 1.0],
        }],
    )
}

/// The `xdr:grpSp` (§20.5.2.17) number `n` of `shapes`, each at its fraction of the group's
/// child extent (§20.1.7.6 `chExt`).
pub(super) fn shapes_xml(n: u32, shapes: &[ShapeSpec<'_>]) -> String {
    let (cx, cy) = (1_000_000_i64, 1_000_000_i64);
    let hex = |c: &str| {
        (c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit())).then(|| {
            format!(
                r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#,
                c.to_ascii_uppercase()
            )
        })
    };
    let mut sps = String::new();
    for (k, sh) in shapes.iter().enumerate() {
        let geom: String = sh
            .geom
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        let geom = if geom.is_empty() {
            "rect".to_owned()
        } else {
            geom
        };
        let fill_xml = match sh.fill {
            Some("none") => "<a:noFill/>".to_owned(),
            Some(c) => hex(c).unwrap_or_default(),
            None => r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill>"#.to_owned(),
        };
        let line_xml = match sh.line {
            Some("none") => "<a:ln><a:noFill/></a:ln>".to_owned(),
            Some(c) => hex(c).map_or_else(String::new, |f| format!(r#"<a:ln w="12700">{f}</a:ln>"#)),
            None => r#"<a:ln w="12700"><a:solidFill><a:schemeClr val="accent1"><a:shade val="50000"/></a:schemeClr></a:solidFill></a:ln>"#.to_owned(),
        };
        // Light text on a fill, dark text on none.
        let text_colour = if sh.fill == Some("none") {
            "tx1"
        } else {
            "lt1"
        };
        let body = if sh.text.is_empty() {
            String::new()
        } else {
            let paras: String = sh
                .text
                .split('\n')
                .map(|line| {
                    if line.is_empty() {
                        r#"<a:p><a:pPr algn="ctr"/></a:p>"#.to_owned()
                    } else {
                        format!(
                            r#"<a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-US" sz="1100"><a:solidFill><a:schemeClr val="{text_colour}"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>"#,
                            esc(line)
                        )
                    }
                })
                .collect();
            format!(r#"<xdr:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/>{paras}</xdr:txBody>"#)
        };
        let id = 2 * n + 1 + u32::try_from(k).unwrap_or(0);
        let name = sh
            .name
            .filter(|v| !v.trim().is_empty())
            .map_or_else(|| format!("Shape {id}"), esc);
        let descr = sh
            .descr
            .filter(|d| !d.is_empty())
            .map(|d| format!(r#" descr="{}""#, esc(d)))
            .unwrap_or_default();
        #[allow(clippy::cast_possible_truncation)]
        let at = |f: f64, size: i64| (f.clamp(0.0, 1.0) * size as f64).round() as i64;
        let [l, t, r, b] = sh.bounds;
        let (x, y) = (at(l, cx), at(t, cy));
        let (w, h) = ((at(r, cx) - x).max(0), (at(b, cy) - y).max(0));
        sps.push_str(&format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="{name}"{descr}/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{fill_xml}{line_xml}</xdr:spPr>{body}</xdr:sp>"#
        ));
    }
    format!(
        r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="{g}" name="Group {n}"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/><a:chOff x="0" y="0"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></xdr:grpSpPr>{sps}</xdr:grpSp>"#,
        g = 2 * n,
    )
}

#[cfg(test)]
mod tests {
    use super::super::SheetEngine;
    use serde_json::json;

    const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    #[test]
    fn shapes_and_pictures_are_drawn_and_survive_saving() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        let run = |e: &mut SheetEngine, v: serde_json::Value| e.exec_json(&v.to_string()).unwrap();
        run(
            &mut e,
            json!({ "cmd": "insertDrawing", "sheet": 0, "from": [1, 1], "to": [6, 4],
                "shape": "ellipse", "text": "Hi & bye" }),
        );
        run(
            &mut e,
            json!({ "cmd": "insertDrawing", "sheet": 0, "from": [8, 1], "to": [12, 3],
                "image": PNG_1X1 }),
        );
        let ws = &e.workbook().unwrap().sheets[0];
        assert_eq!(ws.shape_groups.len(), 2);
        assert!(ws.shape_groups[0].grp_sp.contains(r#"prst="ellipse""#));
        assert!(ws.shape_groups[0].grp_sp.contains("Hi &amp; bye"));
        assert_eq!(ws.shape_groups[1].images.len(), 1);
        assert!(e.undo().is_ok());
        assert_eq!(e.workbook().unwrap().sheets[0].shape_groups.len(), 1);
        assert!(e.redo().is_ok());
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "x.xlsx").unwrap();
        let ws = &back.workbook().unwrap().sheets[0];
        assert_eq!(ws.shape_groups.len(), 2);
        assert!(ws.shape_groups.iter().any(|g| g.grp_sp.contains("ellipse")));
        assert!(ws
            .shape_groups
            .iter()
            .any(|g| g.grp_sp.contains("blip") && g.from.row == 8));
        // A bad picture is refused.
        let bad = json!({ "cmd": "insertDrawing", "sheet": 0, "from": [0, 0], "to": [1, 1],
            "image": "AAAA" });
        assert!(e.exec_json(&bad.to_string()).is_err());
    }
}
