//! New shapes, text boxes, lines and pictures over the cells, with the properties the reference
//! gives them (ECMA-376 Part 1, §20.5.2.29 sp, §20.5.2.13 cxnSp, §20.5.2.25 pic).

use super::cmd::Recalc;
use super::shape_arrange::{place_frame, set_frame, Turn};
use super::shape_xml;
use super::shapes_cmd::DrawingView;
use super::shapes_copy::{image_name, last_id, new_key};
use super::{SheetEngine, ViewRequest};
use crate::{EngineError, Result};
use base64::Engine as _;
use bo_model::sheet::{CellRef, ControlPlacement, SheetShapeGroup};
use bo_sheet::geometry::Rect;
use bo_sheet::viewport::Hit;
use serde_json::{json, Value};

/// Shapes that are lines (§20.5.2.13 cxnSp): name, geometry, arrow heads at start and end.
const LINES: [(&str, &str, bool, bool); 9] = [
    ("line", "line", false, false),
    ("lineArrow", "straightConnector1", false, true),
    ("lineDoubleArrow", "straightConnector1", true, true),
    ("elbow", "bentConnector3", false, false),
    ("elbowArrow", "bentConnector3", false, true),
    ("elbowDoubleArrow", "bentConnector3", true, true),
    ("curve", "curvedConnector3", false, false),
    ("curveArrow", "curvedConnector3", false, true),
    ("curveDoubleArrow", "curvedConnector3", true, true),
];

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// References into the theme's format scheme (§20.5.2.30 style).
fn style(line: u8, fill: u8, dark_line: bool, text: &str) -> String {
    let color = if dark_line {
        r#"<a:schemeClr val="accent1"><a:shade val="15000"/></a:schemeClr>"#
    } else {
        r#"<a:schemeClr val="accent1"/>"#
    };
    format!(
        r#"<xdr:style><a:lnRef idx="{line}">{color}</a:lnRef><a:fillRef idx="{fill}"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="{text}"/></a:fontRef></xdr:style>"#
    )
}

fn shape_xml_of(id: u32, name: &str, shape: &str) -> Result<String> {
    if let Some((_, geom, start, end)) = LINES.iter().find(|l| l.0 == shape) {
        // §20.1.8.38 headEnd, §20.1.8.57 tailEnd.
        let heads = [
            if *start {
                r#"<a:headEnd type="triangle"/>"#
            } else {
                ""
            },
            if *end {
                r#"<a:tailEnd type="triangle"/>"#
            } else {
                ""
            },
        ]
        .concat();
        let line = if heads.is_empty() {
            String::new()
        } else {
            format!("<a:ln>{heads}</a:ln>")
        };
        return Ok(format!(
            r#"<xdr:cxnSp macro=""><xdr:nvCxnSpPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{line}</xdr:spPr>{}</xdr:cxnSp>"#,
            style(1, 0, false, "tx1")
        ));
    }
    if shape == WORD_ART {
        return Ok(format!(
            r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></xdr:spPr><xdr:txBody><a:bodyPr wrap="none" lIns="91440" tIns="45720" rIns="91440" bIns="45720"><a:spAutoFit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:endParaRPr lang="en-US" sz="{}"/></a:p></xdr:txBody></xdr:sp>"#,
            WORD_ART_SIZE * 100
        ));
    }
    let boxed = shape == "textBox";
    let geom = if boxed { "rect" } else { shape };
    if bo_drawingml::preset(geom).is_none() {
        return Err(bad("unknown shape"));
    }
    let (kind, look, style, body) = if boxed {
        (
            r#" txBox="1""#,
            r#"<a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:ln w="9525" cmpd="sng"><a:solidFill><a:schemeClr val="lt1"><a:shade val="50000"/></a:schemeClr></a:solidFill></a:ln>"#,
            style(0, 0, false, "dk1"),
            r#"<a:bodyPr vertOverflow="clip" horzOverflow="clip" wrap="square" rtlCol="0" anchor="t"/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" sz="1100"/></a:p>"#,
        )
    } else {
        (
            "",
            "",
            style(2, 1, true, "lt1"),
            r#"<a:bodyPr vertOverflow="clip" horzOverflow="clip" rtlCol="0" anchor="t"/><a:lstStyle/><a:p><a:pPr algn="l"/><a:endParaRPr lang="en-US" sz="1100"/></a:p>"#,
        )
    };
    Ok(format!(
        r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{id}" name="{name}"/><xdr:cNvSpPr{kind}/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{look}</xdr:spPr>{style}<xdr:txBody>{body}</xdr:txBody></xdr:sp>"#
    ))
}

/// A §20.5.2.25 `pic` of image part `part`; `name` and `descr` are escaped.
pub(super) fn picture_xml(id: u32, name: &str, part: &str, descr: Option<&str>) -> String {
    let descr = descr.map_or(String::new(), |d| format!(r#" descr="{d}""#));
    format!(
        r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="{name}"{descr}/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{part}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>"#
    )
}

/// A text without a box around it that is as large as its text.
const WORD_ART: &str = "wordArt";
/// Size of its text in points (measured on the reference app).
const WORD_ART_SIZE: u16 = 54;

impl SheetEngine {
    /// Runs several edits as one undo step; a failed one leaves the workbook as it was.
    pub(super) fn one_step<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let depth = self.undo.len();
        let before = Box::new(self.wb()?.clone());
        let done = f(self);
        if done.is_err() {
            while self.undo.len() > depth {
                self.undo()?;
            }
            return done;
        }
        self.undo.truncate(depth);
        self.undo.push(super::UndoEntry::Workbook(before));
        done
    }

    /// A text in WordArt style `style`, in the middle of `rect`: `{ index }`.
    pub(super) fn put_word_art(
        &mut self,
        sheet: usize,
        rect: [f64; 4],
        view: Option<DrawingView>,
        cell: Option<[u32; 2]>,
        (style, text): (usize, &str),
        name: &str,
    ) -> Result<Value> {
        if text.trim().is_empty() {
            return Err(bad("no text"));
        }
        if style >= crate::slide_edit::style_cmds::WORD_ART_STYLES {
            return Err(bad("unknown WordArt style"));
        }
        let size = f32::from(WORD_ART_SIZE);
        let face = self
            .fonts
            .resolve("Calibri", false, false)
            .ok_or_else(|| bad("no font"))?;
        // §21.1.2.1.1 bodyPr: the insets, 7.2 pt at the sides and 3.6 pt above and below.
        let w = (text.lines())
            .map(|l| f64::from(self.fonts.measure(face, l, size)))
            .fold(0.0, f64::max)
            + 14.4;
        let h = text.lines().count() as f64 * f64::from(size) * 1.2207 + 7.2;
        let [x, y, rw, rh] = rect;
        let at = [
            (x + (rw - w) / 2.0).max(0.0),
            (y + (rh - h) / 2.0).max(0.0),
            w,
            h,
        ];
        self.one_step(|e| {
            let r = e.put_drawing(
                sheet,
                at,
                view,
                cell,
                Some(WORD_ART),
                Some(text.to_owned()),
                None,
                name,
            )?;
            let index = r["index"].as_u64().unwrap_or_default() as usize;
            let look = json!({ "cmd": "wordArtStyle", "style": style });
            e.format_shapes(sheet, &[index], &look)?;
            Ok(r)
        })
    }

    /// The point of the sheet under point (`x`, `y`) of `view`.
    pub(super) fn under(
        &mut self,
        sheet: usize,
        view: DrawingView,
        x: f64,
        y: f64,
    ) -> Result<(f64, f64)> {
        let (layout, geom) = self.layout(&ViewRequest {
            sheet,
            scroll_x: view.scroll_x,
            scroll_y: view.scroll_y,
            width: view.width,
            height: view.height,
        })?;
        let Hit::Cell(c) = layout.hit_test(geom, x, y) else {
            return Err(bad("not over the cells"));
        };
        let p = layout
            .pane_of(c.row, c.col)
            .ok_or_else(|| bad("not over the cells"))?;
        Ok((p.to_sheet_x(x), y - p.screen.y + p.sheet_y))
    }

    /// Puts a new object at `rect` (points of the sheet, of `view` or from
    /// the corner of `cell`; negative sizes run a line
    /// up or to the left): `{ index }`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put_drawing(
        &mut self,
        sheet: usize,
        rect: [f64; 4],
        view: Option<DrawingView>,
        cell: Option<[u32; 2]>,
        shape: Option<&str>,
        text: Option<String>,
        image: Option<&str>,
        name: &str,
    ) -> Result<Value> {
        let [mut x, mut y, mut w, mut h] = rect;
        if rect.iter().any(|v| !v.is_finite()) {
            return Err(bad("bad place"));
        }
        if let Some(view) = view {
            (x, y) = self.under(sheet, view, x, y)?;
        }
        if let Some([row, col]) = cell {
            let geom = self.geometry(sheet)?;
            (x, y) = (geom.col_x(col) + x, geom.row_y(row) + y);
        }
        let bytes = image
            .map(|b| base64::engine::general_purpose::STANDARD.decode(b))
            .transpose()
            .map_err(|_| bad("bad image data"))?;
        // A vector picture is kept as its drawing.
        let bytes = match bytes {
            Some(b) if super::drawing_insert::image_ext(&b).is_none() => Some(
                crate::doc_picture::svg_fallback(&b)
                    .map(|(png, _, _)| png)
                    .ok_or_else(|| bad("unknown picture format"))?,
            ),
            other => other,
        };
        if let Some((pw, ph)) = bytes.as_deref().and_then(crate::edit::image_size) {
            if w <= 0.0 || h <= 0.0 {
                // 96 pixels to the inch.
                (w, h) = (f64::from(pw) * 0.75, f64::from(ph) * 0.75);
            }
        }
        if view.is_some() && bo_sheet::viewport::right_to_left(self.sheet(sheet)?) {
            // Drawn from its left edge, it starts at its right edge.
            x -= w;
        }
        let turn = Turn {
            rot: 0,
            flip_h: w < 0.0,
            flip_v: h < 0.0,
        };
        let at = Rect {
            x: x.min(x + w).max(0.0),
            y: y.min(y + h).max(0.0),
            w: w.abs(),
            h: h.abs(),
        };
        let geom = self.geometry(sheet)?.clone();
        self.edit(sheet, Recalc::No, |wb, _| {
            let id = last_id(&wb.sheets[sheet].shape_groups) + 1;
            let name = bo_opc::xml::escape(&format!("{name} {}", id - 1));
            let mut images = Vec::new();
            let xml = if let Some(bytes) = bytes {
                let part = image_name(wb, "", &bytes)?;
                let xml = picture_xml(id, &name, &part, None);
                images.push((part, bytes));
                xml
            } else {
                shape_xml_of(id, &name, shape.unwrap_or("rect"))?
            };
            let mut e = shape_xml::parse(&xml).ok_or_else(|| bad("unknown shape"))?;
            if shape != Some(WORD_ART) {
                super::shape_link_cmd::apply_default(wb, &mut e);
            }
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                shape_xml::set_text(&mut e, &t);
            }
            set_frame(&mut e, at, turn);
            let mut g = SheetShapeGroup {
                to: Some(CellRef::default()),
                placement: if images.is_empty() {
                    ControlPlacement::MoveAndSize
                } else {
                    ControlPlacement::Move
                },
                key: new_key(wb),
                grp_sp: shape_xml::to_text(&e),
                images,
                ..SheetShapeGroup::default()
            };
            place_frame(&mut g, 0, &geom, at);
            let list = &mut wb.sheets[sheet].shape_groups;
            list.push(g);
            Ok(json!({ "index": list.len() - 1 }))
        })
    }
}
