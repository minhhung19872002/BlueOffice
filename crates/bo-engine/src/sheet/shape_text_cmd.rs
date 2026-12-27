//! Text of the shapes over the cells: what an editor over the shape needs to look like it, the
//! change of the text, and drawing a shape without its text while it is typed.

use super::cmd::Recalc;
use super::shape_xml::{self, attr, find};
use super::{shape_theme, smartart_cmd, SheetEngine};
use crate::{EngineError, Result};
use bo_render::Command;
use serde_json::{json, Value};

fn missing() -> EngineError {
    EngineError::Sheet("no such object".into())
}

/// `element` without its text.
pub(super) fn silent(element: &str) -> String {
    let done = shape_xml::parse(element)
        .and_then(|mut e| shape_xml::set_text(&mut e, "").then(|| shape_xml::to_text(&e)));
    done.unwrap_or_else(|| element.to_owned())
}

/// Whether `element` takes text; a box with an equation is edited as one.
pub(super) fn takes_text(element: &str) -> bool {
    let kind = element.trim_start_matches("<xdr:");
    (kind.starts_with("sp") || kind.starts_with("grpSp"))
        && !bo_xlsx::equation::is_equation(element)
        && bo_xlsx::ink::part_of(element).is_none()
        && shape_xml::parse(element).is_some_and(|e| shape_xml::takes_text(&e))
}

impl SheetEngine {
    /// The text of shape `index` with its font, colour and place; `null` for an object without.
    pub(super) fn shape_text(&mut self, sheet: usize, index: usize) -> Result<Value> {
        let g = (self.sheet(sheet)?.shape_groups.get(index))
            .ok_or_else(missing)?
            .clone();
        let Some(el) = shape_xml::parse(&g.grp_sp).filter(shape_xml::takes_text) else {
            return Ok(Value::Null);
        };
        let body = shape_xml::body(&el);
        let text = body.map(shape_xml::text_of).unwrap_or_default();
        // §21.1.2.1.1 bodyPr: insets (EMU) and the place of the text.
        let props = body.and_then(|b| find(b, "bodyPr"));
        let own = |name: &str| props.and_then(|p| attr(p, name));
        #[allow(clippy::cast_precision_loss)]
        let inset = |name: &str, default: i64| {
            own(name).and_then(|v| v.parse().ok()).unwrap_or(default) as f64 / 12_700.0
        };
        let insets = [
            inset("lIns", 91_440),
            inset("tIns", 45_720),
            inset("rIns", 91_440),
            inset("bIns", 45_720),
        ];
        let anchor = match own("anchor") {
            Some("ctr") => "middle",
            Some("b") => "bottom",
            _ => "top",
        };
        let align = body
            .and_then(|b| find(b, "p"))
            .and_then(|p| find(p, "pPr"))
            .and_then(|p| attr(p, "algn"));
        let align = match align {
            Some("ctr") => "center",
            Some("r") => "right",
            Some("just") => "justify",
            _ => "left",
        };
        // Font and colour come from the shape's style, the theme and its list styles: the
        // renderer knows, so a letter is drawn with them.
        let mut sample = el.clone();
        if text.trim().is_empty() {
            shape_xml::set_text(&mut sample, "x");
        }
        let b = bo_sheet::shapes::shape_box(&g, self.geometry(sheet)?);
        #[allow(clippy::cast_possible_truncation)]
        let size = (
            (b.w.max(1.0) * 12_700.0) as i64,
            (b.h.max(1.0) * 12_700.0) as i64,
        );
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let theme = shape_theme(wb);
        let image = |name: &str| smartart_cmd::image_bytes(wb, name).map(<[u8]>::to_vec);
        let assets = bo_pptx::diagram::DiagramAssets {
            theme: theme.as_ref(),
            image: Some(&image),
        };
        let drawn = bo_pptx::diagram::sheet_group_shapes(&shape_xml::to_text(&sample), size)
            .and_then(|s| {
                let mut images = std::collections::BTreeMap::new();
                bo_pptx::diagram::render_shapes(s, &assets, size, &mut self.fonts, &mut images)
            })
            .unwrap_or_default();
        let look = drawn.iter().find_map(|c| match c {
            Command::Glyphs {
                face, size, color, ..
            } => Some((*face, *size, *color)),
            _ => None,
        });
        let (face, size, color) = look.unwrap_or((0, 11.0, bo_render::Rgba(0, 0, 0, 255)));
        let font = self.fonts.info(bo_text::FaceId(face));
        // A turned group or shape turns its text (§20.1.7.6 xfrm@rot).
        let rot: f64 = (shape_xml::frame(&el))
            .and_then(|x| attr(x, "rot"))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        Ok(json!({
            "text": text.replace(shape_xml::LINE, "\n"),
            "font": font.family, "bold": font.bold, "italic": font.italic, "size": size,
            "color": format!("#{:02X}{:02X}{:02X}", color.0, color.1, color.2),
            "align": align, "anchor": anchor, "insets": insets,
            "wrap": own("wrap") != Some("none"),
            "rotation": rot / 60_000.0,
        }))
    }

    /// Replaces the text of shape `index`.
    pub(super) fn set_shape_text(
        &mut self,
        sheet: usize,
        index: usize,
        text: &str,
    ) -> Result<Value> {
        self.typing = None;
        let g = self
            .sheet(sheet)?
            .shape_groups
            .get(index)
            .ok_or_else(missing)?;
        let el = (shape_xml::parse(&g.grp_sp).filter(shape_xml::takes_text))
            .ok_or_else(|| EngineError::Sheet("the object takes no text".into()))?;
        let was = shape_xml::body(&el)
            .map(shape_xml::text_of)
            .unwrap_or_default();
        let text = keep_breaks(&was, &text.replace("\r\n", "\n"));
        if was == text {
            return Ok(json!({ "changed": false }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            let done = bo_xlsx::group::edit_object(wb, sheet, index, &|xml| {
                let mut e = shape_xml::parse(xml)?;
                shape_xml::set_text(&mut e, &text).then(|| shape_xml::to_text(&e))
            });
            done.then(|| json!({ "changed": true })).ok_or_else(missing)
        })
    }

    /// Draws shape `index` without its text until it is set or another call says so.
    pub(super) fn type_in_shape(&mut self, sheet: usize, index: Option<usize>) -> Result<Value> {
        let key = match index {
            Some(i) => Some(
                (self.sheet(sheet)?.shape_groups.get(i))
                    .ok_or_else(missing)?
                    .key
                    .clone(),
            ),
            None => None,
        };
        self.typing = key;
        Ok(json!({ "ok": true }))
    }
}

/// `new` with the line breaks inside paragraphs of `old`, which an editor shows as ends of
/// paragraphs, where the text around them is as it was.
fn keep_breaks(old: &str, new: &str) -> String {
    let old: Vec<char> = old.chars().collect();
    let mut new: Vec<char> = new.chars().collect();
    let same = |a: char, b: char| a == b || (a == shape_xml::LINE && b == '\n');
    let head = (old.iter().zip(&new))
        .take_while(|(a, b)| same(**a, **b))
        .count();
    let tail = (old[head..].iter().rev().zip(new[head..].iter().rev()))
        .take_while(|(a, b)| same(**a, **b))
        .count();
    let (n, m) = (old.len(), new.len());
    new[..head].copy_from_slice(&old[..head]);
    new[m - tail..].copy_from_slice(&old[n - tail..]);
    new.into_iter().collect()
}
