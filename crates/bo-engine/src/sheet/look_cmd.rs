//! Page Layout › Themes and Background, Data › Reapply (BlueSheet).
//!
//! * Themes, Colors, Fonts and Effects change one part of the workbook's theme part
//!   (ECMA-376 Part 1, §14.2.7; §20.1.6.2 clrScheme, §20.1.4.1.18 fontScheme, §20.1.4.1.14
//!   fmtScheme) and keep the others, from the theme and effect sets BlueDoc offers
//!   (`bo_edit::design::THEMES`, `crate::design::EFFECT_SETS`);
//! * the background is the worksheet's `picture` (§18.3.1.67), tiled behind the cells on
//!   screen only;
//! * Reapply sorts and filters again with the remembered `autoFilter` settings.

use super::cmd::Recalc;
use super::SheetEngine;
use crate::design::EFFECT_SETS;
use crate::{EngineError, Result};
use bo_edit::design::{theme_xml, ThemeDef, THEMES};
use bo_model::sheet::Workbook;
use bo_model::slide::{Color, Theme};
use serde::Deserialize;
use serde_json::{json, Value};

/// Part of a theme a gallery changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemePart {
    /// Colours, fonts and effects (Themes).
    #[default]
    All,
    /// The colour scheme (Colors).
    Colors,
    /// The heading and body fonts (Fonts).
    Fonts,
    /// The effect styles of shapes (Effects).
    Effects,
}

/// A command of this module (parsed before [`super::cmd::SheetCommand`]).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LookCommand {
    /// The galleries → `{ themes, effects, current: { colors, fonts, effects } }`.
    WorkbookThemes,
    /// Changes the theme, or one part of it. One undo step.
    ApplyTheme {
        /// Theme id, or effect set id with `part: "effects"`.
        id: String,
        #[serde(default)]
        part: ThemePart,
    },
    /// Whether a sheet has a background → `{ image }` (part name or `null`).
    SheetBackground { sheet: usize },
    /// Puts a picture (base64) behind the cells, or removes it. One undo step.
    SetSheetBackground {
        sheet: usize,
        #[serde(default)]
        image: Option<String>,
    },
    /// Whether Reapply would do something at a cell → `{ active }`.
    FilterState {
        sheet: usize,
        #[serde(default)]
        row: Option<u32>,
        #[serde(default)]
        col: Option<u32>,
    },
    /// Sort and filter again (the table at the cell, else the sheet's AutoFilter).
    ReapplyFilter {
        sheet: usize,
        #[serde(default)]
        row: Option<u32>,
        #[serde(default)]
        col: Option<u32>,
    },
}

impl LookCommand {
    /// Parses a JSON command when it is one of this module.
    pub fn parse(v: &Value) -> Option<Result<LookCommand>> {
        const NAMES: &[&str] = &[
            "workbookThemes",
            "applyTheme",
            "sheetBackground",
            "setSheetBackground",
            "filterState",
            "reapplyFilter",
        ];
        let name = v.get("cmd")?.as_str()?;
        NAMES.contains(&name).then(|| {
            serde_json::from_value(v.clone())
                .map_err(|e| EngineError::Sheet(format!("bad command: {e}")))
        })
    }
}

/// Smallest side in pixels of the tile the background is drawn with.
const MIN_TILE: u32 = 64;
/// Marks the image id of a small background repeated to a larger tile ([`tiled`]).
const TILED: &str = "#tiled";

/// How often a small picture repeats in its tile, across and down.
fn repeats((w, h): (u32, u32)) -> (u32, u32) {
    (
        MIN_TILE.div_ceil(w.max(1)).max(1),
        MIN_TILE.div_ceil(h.max(1)).max(1),
    )
}

/// The background of a sheet for the screen: image id and tile size in points (one image
/// pixel = 1/96 inch). A small pattern becomes one larger tile, so that a screen takes few of
/// them.
pub(super) fn backdrop(wb: &Workbook, sheet: usize) -> Option<(String, f64, f64)> {
    let part = bo_xlsx::background::image_part(wb.sheets.get(sheet)?)?;
    let data = super::smartart_cmd::image_bytes(wb, part)?;
    let (w, h) = bo_sheet::cell_image::pixel_size(data)?;
    let (nx, ny) = repeats((w, h));
    let id = if (nx, ny) == (1, 1) {
        part.to_owned()
    } else {
        format!("{part}{TILED}")
    };
    Some((id, f64::from(w * nx) * 0.75, f64::from(h * ny) * 0.75))
}

/// Bytes of an image part, or of the larger tile of a small background.
pub(super) fn picture(wb: &Workbook, id: &str) -> Option<Vec<u8>> {
    match id.strip_suffix(TILED) {
        Some(part) => tiled(super::smartart_cmd::image_bytes(wb, part)?),
        None => super::smartart_cmd::image_bytes(wb, id).map(<[u8]>::to_vec),
    }
}

/// A PNG of the picture repeated to [`MIN_TILE`] pixels at least.
fn tiled(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = bo_raster::decode_png_rgba(bytes)
        .or_else(|| bo_raster::decode_png_rgba(&bo_raster::transcode_to_png(bytes)?))?;
    let (w, h) = (img.width, img.height);
    let (nx, ny) = repeats((w, h));
    let row = w as usize * 4;
    let mut pixels = Vec::with_capacity(img.pixels.len() * (nx * ny) as usize);
    for y in 0..h * ny {
        let from = (y % h) as usize * row;
        let line = img.pixels.get(from..from + row)?;
        for _ in 0..nx {
            pixels.extend_from_slice(line);
        }
    }
    bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
        width: w * nx,
        height: h * ny,
        pixels,
    })
}

fn parsed(def: &ThemeDef) -> Result<Theme> {
    bo_drawingml::theme::parse_theme(theme_xml(def).as_bytes(), "/xl/theme/theme1.xml")
        .map_err(|e| EngineError::Sheet(e.to_string()))
}

/// Theme colours (dk1, lt1, dk2, lt2, accents, links) of a workbook without a theme part.
fn default_colors() -> Vec<(String, Color)> {
    // SpreadsheetML theme indexes (§18.3.1.15 `theme`) in clrScheme order.
    const SLOTS: [(&str, u32); 12] = [
        ("dk1", 1),
        ("lt1", 0),
        ("dk2", 3),
        ("lt2", 2),
        ("accent1", 4),
        ("accent2", 5),
        ("accent3", 6),
        ("accent4", 7),
        ("accent5", 8),
        ("accent6", 9),
        ("hlink", 10),
        ("folHlink", 11),
    ];
    SLOTS
        .iter()
        .map(|(slot, i)| {
            let (r, g, b) = bo_sheet::color::theme_rgb(*i, None);
            let rgb = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
            ((*slot).to_owned(), Color::srgb(rgb))
        })
        .collect()
}

/// The theme of a workbook without a theme part: the default colours, fonts and formats.
pub(super) fn default_theme() -> Result<Theme> {
    // "slate" has the default font pair (Calibri).
    let def = THEMES
        .iter()
        .find(|t| t.id == "slate")
        .or(THEMES.first())
        .ok_or_else(|| EngineError::Unsupported("noTheme".into()))?;
    let mut t = parsed(def)?;
    t.name = Some("BlueOffice".into());
    t.colors.name = "BlueOffice".into();
    t.fonts.name = "BlueOffice".into();
    t.formats.name = Some("BlueOffice".into());
    t.colors.colors = default_colors();
    Ok(t)
}

impl SheetEngine {
    /// The workbook's theme; one with the default colours when it has no theme part.
    fn base_theme(&self) -> Result<Theme> {
        super::theme_file::parsed_theme(self.wb()?).map_or_else(default_theme, Ok)
    }

    /// Runs a command of this module.
    pub(super) fn look_command(&mut self, cmd: LookCommand) -> Result<Value> {
        match cmd {
            LookCommand::WorkbookThemes => {
                let theme = super::theme_file::parsed_theme(self.wb()?);
                let base = self.base_theme()?;
                let by_name = |n: Option<&str>| {
                    THEMES
                        .iter()
                        .find(|t| Some(t.name) == n)
                        .map(|t| t.id.to_owned())
                };
                let effects = theme
                    .as_ref()
                    .and_then(|t| t.formats.name.as_deref())
                    .and_then(|n| EFFECT_SETS.iter().find(|(_, name, _)| *name == n))
                    .map(|(id, ..)| *id);
                Ok(json!({
                    "themes": THEMES
                        .iter()
                        .map(|t| json!({
                            "id": t.id,
                            "colors": t.colors,
                            "major": t.major,
                            "minor": t.minor,
                        }))
                        .collect::<Vec<_>>(),
                    "effects": EFFECT_SETS.iter().map(|(id, ..)| *id).collect::<Vec<_>>(),
                    "current": {
                        "colors": by_name(theme.as_ref().map(|t| t.colors.name.as_str())),
                        "fonts": by_name(theme.as_ref().map(|t| t.fonts.name.as_str())),
                        "effects": effects,
                        "major": base.fonts.major.latin.typeface,
                        "minor": base.fonts.minor.latin.typeface,
                    },
                }))
            }
            LookCommand::ApplyTheme { id, part } => {
                self.writable()?;
                let unknown = || EngineError::Sheet(format!("unknown theme {id}"));
                let xml = if part == ThemePart::Effects {
                    crate::design::with_effects(&self.base_theme()?, &id).ok_or_else(unknown)?
                } else {
                    let def = THEMES.iter().find(|t| t.id == id).ok_or_else(unknown)?;
                    if part == ThemePart::All {
                        theme_xml(def)
                    } else {
                        let new = parsed(def)?;
                        let mut t = self.base_theme()?;
                        if part == ThemePart::Colors {
                            t.colors = new.colors;
                        } else {
                            t.fonts = new.fonts;
                        }
                        String::from_utf8(bo_drawingml::theme::write_theme(&t))
                            .map_err(|_| unknown())?
                    }
                };
                self.set_theme_xml(xml.into_bytes())?;
                Ok(json!({ "ok": true }))
            }
            LookCommand::SheetBackground { sheet } => {
                Ok(json!({ "image": bo_xlsx::background::image_part(self.sheet(sheet)?) }))
            }
            LookCommand::SetSheetBackground { sheet, image } => {
                self.writable()?;
                super::protect::check(self.sheet(sheet)?, super::protect::Action::Objects)?;
                let bytes = image
                    .map(|b| {
                        use base64::Engine as _;
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(b.trim())
                            .map_err(|_| EngineError::Sheet("badPicture".into()))?;
                        // Kept as they are: the formats every spreadsheet draws.
                        let ok = bo_sheet::cell_image::pixel_size(&bytes).is_some();
                        let bytes = if ok {
                            bytes
                        } else {
                            bo_raster::transcode_to_png(&bytes)
                                .ok_or_else(|| EngineError::Sheet("badPicture".into()))?
                        };
                        Ok::<_, EngineError>(bytes)
                    })
                    .transpose()?;
                self.edit(sheet, Recalc::No, |wb, _| {
                    let ext = bytes.as_deref().map(|b| {
                        if b.starts_with(&[0xFF, 0xD8]) {
                            "jpeg"
                        } else if b.starts_with(b"GIF8") {
                            "gif"
                        } else if b.starts_with(b"BM") {
                            "bmp"
                        } else {
                            "png"
                        }
                    });
                    bo_xlsx::background::set_image(wb, sheet, bytes.as_deref().zip(ext));
                    Ok(json!({ "image": bo_xlsx::background::image_part(&wb.sheets[sheet]) }))
                })
            }
            LookCommand::FilterState { sheet, row, col } => {
                let ws = self.sheet(sheet)?;
                let active = super::sortfilter_cmd::reapply_target(ws, row, col)
                    .is_some_and(|(_, af)| super::sortfilter_cmd::has_state(&af));
                Ok(json!({ "active": active }))
            }
            LookCommand::ReapplyFilter { sheet, row, col } => {
                self.writable()?;
                self.reapply_filter(sheet, row, col)
            }
        }
    }
}

#[cfg(test)]
#[path = "look_cmd_tests.rs"]
mod tests;
