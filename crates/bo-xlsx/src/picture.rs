//! Pictures of a worksheet drawing, for export to other formats: `xdr:pic` (ECMA-376 Part 1,
//! §20.5.2.25) in a two-cell (§20.5.2.33), one-cell (§20.5.2.24) or absolute (§20.5.2.1)
//! anchor, whose `a:blip` (§20.1.8.13) embeds an image part. The drawing part and its
//! relationships stay opaque in the model ([`bo_model::sheet::Opaque::parts`]); this reads them.

use crate::chart::{anchor_cell, parse_dom, Node};
use bo_model::sheet::{CellRef, Workbook};
use bo_opc::{parse_relationships, rels_part_name, resolve_target, TargetMode};

/// EMUs per point (§20.1.2.1 ST_Coordinate: 12 700 EMU = 1 pt).
const EMU_PER_PT: f64 = 12_700.0;
/// Pictures read from one sheet at most.
const MAX_PICTURES: usize = 1_000;

/// One picture of a sheet drawing. Offsets and sizes are in points.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetPicture {
    /// `xdr:from`: top-left cell and the offset into it (two- and one-cell anchors).
    pub from: Option<(CellRef, f64, f64)>,
    /// `xdr:to`: bottom-right cell and the offset into it (two-cell anchors).
    pub to: Option<(CellRef, f64, f64)>,
    /// `xdr:pos` of an absolute anchor, from the sheet's top-left corner.
    pub pos: Option<(f64, f64)>,
    /// `xdr:ext` of a one-cell or absolute anchor, else the shape's `a:xfrm/a:ext`.
    pub size: Option<(f64, f64)>,
    /// `xdr:cNvPr@name` (§20.5.2.8).
    pub name: String,
    /// `xdr:cNvPr@descr`: alternative text.
    pub descr: Option<String>,
    /// The image part (absolute name).
    pub image: String,
    /// The image bytes.
    pub data: Vec<u8>,
}

fn emu(n: &Node, name: &str) -> f64 {
    n.child(name)
        .and_then(|c| c.text.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map_or(0.0, |v| v / EMU_PER_PT)
}

fn cell(n: &Node) -> (CellRef, f64, f64) {
    (anchor_cell(n), emu(n, "colOff"), emu(n, "rowOff"))
}

fn pair(n: Option<&Node>, a: &str, b: &str) -> Option<(f64, f64)> {
    let n = n?;
    let v = |k: &str| {
        n.attr(k)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v / EMU_PER_PT)
    };
    Some((v(a)?, v(b)?))
}

/// The pictures of sheet `sheet` (empty when it has no drawing or the parts are missing).
#[must_use]
pub fn sheet_pictures(wb: &Workbook, sheet: usize) -> Vec<SheetPicture> {
    let Some(ws) = wb.sheets.get(sheet) else {
        return Vec::new();
    };
    let part = |name: &str| wb.opaque.parts.iter().find(|p| p.name == name);
    let mut out = Vec::new();
    for rel in ws
        .rels
        .iter()
        .filter(|r| !r.external && r.rel_type.ends_with("/drawing"))
    {
        let drawing = rel.target.as_str();
        let Some(dom) = part(drawing).and_then(|p| parse_dom(&p.data, drawing)) else {
            continue;
        };
        let rels_name = rels_part_name(drawing);
        let rels = part(&rels_name)
            .and_then(|p| parse_relationships(&p.data, &rels_name).ok())
            .unwrap_or_default();
        for anchor in &dom.children {
            if out.len() >= MAX_PICTURES {
                return out;
            }
            let Some(pic) = anchor.child("pic") else {
                continue;
            };
            let mut blips = Vec::new();
            pic.descendants("blip", &mut blips);
            let Some(image) = blips
                .first()
                .and_then(|b| b.attr("embed"))
                .and_then(|id| {
                    rels.iter()
                        .find(|r| r.id == id && r.mode == TargetMode::Internal)
                })
                .map(|r| resolve_target(drawing, &r.target))
            else {
                continue;
            };
            let Some(data) = part(&image).map(|p| p.data.clone()) else {
                continue;
            };
            let nv = pic.child("nvPicPr").and_then(|n| n.child("cNvPr"));
            let xfrm_ext = pic
                .child("spPr")
                .and_then(|s| s.child("xfrm"))
                .and_then(|x| x.child("ext"));
            out.push(SheetPicture {
                from: anchor.child("from").map(cell),
                to: anchor.child("to").map(cell),
                pos: pair(anchor.child("pos"), "x", "y"),
                size: pair(anchor.child("ext"), "cx", "cy").or_else(|| pair(xfrm_ext, "cx", "cy")),
                name: nv
                    .and_then(|n| n.attr("name"))
                    .unwrap_or_default()
                    .to_owned(),
                descr: nv
                    .and_then(|n| n.attr("descr"))
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned),
                image,
                data,
            });
        }
    }
    out
}

/// A fill or line colour of a shape (§20.1.8.54 solidFill, §20.1.8.44 noFill).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeColor {
    /// `noFill`.
    None,
    /// `srgbClr@val` (§20.1.2.3.32), `RRGGBB`.
    Rgb(u32),
    /// `schemeClr@val` (§20.1.2.3.29), e.g. `accent1` (colour transforms ignored).
    Scheme(String),
}

/// One preset shape (`xdr:sp`, §20.5.2.29) of a sheet drawing. Offsets and sizes in points.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetShapeInfo {
    /// `xdr:from` (two- and one-cell anchors).
    pub from: Option<(CellRef, f64, f64)>,
    /// `xdr:to` (two-cell anchors).
    pub to: Option<(CellRef, f64, f64)>,
    /// `xdr:pos` of an absolute anchor.
    pub pos: Option<(f64, f64)>,
    /// `xdr:ext` of a one-cell or absolute anchor, else the shape's `a:xfrm/a:ext`.
    pub size: Option<(f64, f64)>,
    /// `xdr:cNvPr@name`.
    pub name: String,
    /// `xdr:cNvPr@descr`.
    pub descr: Option<String>,
    /// `a:prstGeom@prst` (§20.1.9.18); `rect` for a custom geometry.
    pub geom: String,
    /// Text of `xdr:txBody`, paragraphs separated by `\n`.
    pub text: String,
    /// `spPr` fill, else the style's `fillRef` colour (§20.1.4.2.10).
    pub fill: Option<ShapeColor>,
    /// `spPr/ln` fill, else the style's `lnRef` colour (§20.1.4.2.19).
    pub line: Option<ShapeColor>,
}

fn colour_of(n: &Node) -> Option<ShapeColor> {
    if n.child("noFill").is_some() {
        return Some(ShapeColor::None);
    }
    let solid = n.child("solidFill")?;
    if let Some(c) = solid.child("srgbClr").and_then(|c| c.attr("val")) {
        return u32::from_str_radix(c.trim(), 16).ok().map(ShapeColor::Rgb);
    }
    solid
        .child("schemeClr")
        .and_then(|c| c.attr("val"))
        .map(|v| ShapeColor::Scheme(v.to_owned()))
}

fn style_colour(sp: &Node, name: &str) -> Option<ShapeColor> {
    let r = sp.child("style")?.child(name)?;
    if r.attr("idx") == Some("0") {
        return Some(ShapeColor::None);
    }
    r.child("schemeClr")
        .and_then(|c| c.attr("val"))
        .map(|v| ShapeColor::Scheme(v.to_owned()))
        .or_else(|| {
            r.child("srgbClr")
                .and_then(|c| c.attr("val"))
                .and_then(|v| u32::from_str_radix(v.trim(), 16).ok())
                .map(ShapeColor::Rgb)
        })
}

/// The shape of an `xdr:sp` node (`None` when its fill is a picture).
fn shape_of(sp: &Node) -> Option<SheetShapeInfo> {
    let pr = sp.child("spPr");
    if pr.is_some_and(|p| p.child("blipFill").is_some()) {
        return None;
    }
    let nv = sp.child("nvSpPr").and_then(|n| n.child("cNvPr"));
    let text = sp
        .child("txBody")
        .map(|b| {
            b.children
                .iter()
                .filter(|p| p.name == "p")
                .take(1_000)
                .map(|p| {
                    let mut ts = Vec::new();
                    p.descendants("t", &mut ts);
                    ts.iter().map(|t| t.text.as_str()).collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let xfrm_ext = pr
        .and_then(|s| s.child("xfrm"))
        .and_then(|x| x.child("ext"));
    Some(SheetShapeInfo {
        from: None,
        to: None,
        pos: None,
        size: pair(xfrm_ext, "cx", "cy"),
        name: nv
            .and_then(|n| n.attr("name"))
            .unwrap_or_default()
            .to_owned(),
        descr: nv
            .and_then(|n| n.attr("descr"))
            .filter(|d| !d.is_empty())
            .map(str::to_owned),
        geom: pr
            .and_then(|p| p.child("prstGeom"))
            .and_then(|g| g.attr("prst"))
            .unwrap_or("rect")
            .to_owned(),
        text,
        fill: pr
            .and_then(colour_of)
            .or_else(|| style_colour(sp, "fillRef")),
        line: pr
            .and_then(|p| p.child("ln"))
            .and_then(colour_of)
            .or_else(|| style_colour(sp, "lnRef")),
    })
}

/// The preset shapes directly in the anchors of sheet `sheet`'s drawing.
#[must_use]
pub fn sheet_shapes(wb: &Workbook, sheet: usize) -> Vec<SheetShapeInfo> {
    let Some(ws) = wb.sheets.get(sheet) else {
        return Vec::new();
    };
    let part = |name: &str| wb.opaque.parts.iter().find(|p| p.name == name);
    let mut out = Vec::new();
    for rel in ws
        .rels
        .iter()
        .filter(|r| !r.external && r.rel_type.ends_with("/drawing"))
    {
        let drawing = rel.target.as_str();
        let Some(dom) = part(drawing).and_then(|p| parse_dom(&p.data, drawing)) else {
            continue;
        };
        for anchor in &dom.children {
            if out.len() >= MAX_PICTURES {
                return out;
            }
            let Some(mut sh) = anchor.child("sp").and_then(shape_of) else {
                continue;
            };
            sh.from = anchor.child("from").map(cell);
            sh.to = anchor.child("to").map(cell);
            sh.pos = pair(anchor.child("pos"), "x", "y");
            sh.size = pair(anchor.child("ext"), "cx", "cy").or(sh.size);
            out.push(sh);
        }
    }
    out
}

/// The one shape of a group element (`xdr:grpSp` holding exactly one `xdr:sp`), e.g. a shape
/// inserted on the sheet; `None` for other groups.
#[must_use]
pub fn group_shape(grp_sp: &str) -> Option<SheetShapeInfo> {
    // The fragment uses the drawing's prefixes; declare them around it.
    let wrapped = format!(
        r#"<w xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{grp_sp}</w>"#
    );
    let dom = parse_dom(wrapped.as_bytes(), "grpSp")?;
    let root = dom.child("grpSp")?;
    let mut sps = Vec::new();
    root.descendants("sp", &mut sps);
    let mut pics = Vec::new();
    root.descendants("pic", &mut pics);
    if sps.len() != 1 || !pics.is_empty() {
        return None;
    }
    shape_of(sps[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{OpaquePart, OpaqueRel};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

    #[test]
    fn reads_pictures_of_two_cell_one_cell_and_absolute_anchors() {
        let mut wb = Workbook::new();
        wb.sheets[0].rels.push(OpaqueRel {
            id: "rId9".into(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing"
                .into(),
            target: "/xl/drawings/drawing1.xml".into(),
            external: false,
        });
        let pic = |id: u32, descr: &str| {
            format!(
                r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="Ảnh {id}" descr="{descr}"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId1"/></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="254000" cy="127000"/></a:xfrm></xdr:spPr></xdr:pic>"#
            )
        };
        let drawing = format!(
            r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>12700</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>25400</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{}<xdr:clientData/></xdr:twoCellAnchor><xdr:oneCellAnchor><xdr:from><xdr:col>6</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="635000" cy="381000"/>{}<xdr:clientData/></xdr:oneCellAnchor><xdr:absoluteAnchor><xdr:pos x="127000" y="254000"/><xdr:ext cx="127000" cy="127000"/>{}<xdr:clientData/></xdr:absoluteAnchor><xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp/><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#,
            pic(2, "Logo"),
            pic(3, ""),
            pic(4, "")
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#;
        for (name, data) in [
            ("/xl/drawings/drawing1.xml", drawing.into_bytes()),
            (
                "/xl/drawings/_rels/drawing1.xml.rels",
                rels.as_bytes().to_vec(),
            ),
            ("/xl/media/image1.png", PNG.to_vec()),
        ] {
            wb.opaque.parts.push(OpaquePart {
                name: name.into(),
                content_type: None,
                data,
            });
        }
        let p = sheet_pictures(&wb, 0);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].from, Some((CellRef::new(2, 1), 1.0, 2.0)));
        assert_eq!(p[0].to, Some((CellRef::new(9, 4), 0.0, 0.0)));
        assert_eq!(p[0].size, Some((20.0, 10.0)));
        assert_eq!(p[0].name, "Ảnh 2");
        assert_eq!(p[0].descr.as_deref(), Some("Logo"));
        assert_eq!(p[0].image, "/xl/media/image1.png");
        assert_eq!(p[0].data, PNG);
        assert_eq!(p[1].to, None);
        assert_eq!(p[1].size, Some((50.0, 30.0)));
        assert_eq!(p[1].descr, None);
        assert_eq!(p[2].from, None);
        assert_eq!(p[2].pos, Some((10.0, 20.0)));
        assert_eq!(sheet_pictures(&wb, 3).len(), 0);
    }

    #[test]
    fn reads_shapes_with_text_and_colours() {
        let g = r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="2" name="G"/></xdr:nvGrpSpPr><xdr:sp><xdr:nvSpPr><xdr:cNvPr id="3" name="Hình 1" descr="Mô tả"/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="ellipse"/><a:solidFill><a:srgbClr val="FFC000"/></a:solidFill><a:ln><a:noFill/></a:ln></xdr:spPr><xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent2"/></a:fillRef></xdr:style><xdr:txBody><a:p><a:r><a:t>Dòng </a:t></a:r><a:r><a:t>1</a:t></a:r></a:p><a:p/><a:p><a:r><a:t>&lt;3&gt;</a:t></a:r></a:p></xdr:txBody></xdr:sp></xdr:grpSp>"#;
        let s = group_shape(g).unwrap();
        assert_eq!(s.geom, "ellipse");
        assert_eq!(s.text, "Dòng 1\n\n<3>");
        assert_eq!(s.fill, Some(ShapeColor::Rgb(0xFF_C000)));
        assert_eq!(s.line, Some(ShapeColor::None));
        assert_eq!(s.name, "Hình 1");
        assert_eq!(s.descr.as_deref(), Some("Mô tả"));
        // The style's colours when the shape has none; picture fills are not shapes.
        let g2 = g.replace(
            r#"<a:solidFill><a:srgbClr val="FFC000"/></a:solidFill><a:ln><a:noFill/></a:ln>"#,
            "",
        );
        let s2 = group_shape(&g2).unwrap();
        assert_eq!(s2.fill, Some(ShapeColor::Scheme("accent2".into())));
        assert_eq!(s2.line, Some(ShapeColor::Scheme("accent1".into())));
        assert!(group_shape(&g.replace(
            "<a:prstGeom",
            r#"<a:blipFill><a:blip r:embed="x"/></a:blipFill><a:prstGeom"#
        ))
        .is_none());
        let two = g.replace("</xdr:grpSp>", "<xdr:sp/></xdr:grpSp>");
        assert!(group_shape(&two).is_none());
    }
}
