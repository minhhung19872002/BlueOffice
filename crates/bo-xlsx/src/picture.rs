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
}
