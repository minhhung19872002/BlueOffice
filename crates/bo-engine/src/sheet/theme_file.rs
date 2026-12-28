//! Theme files (`.thmx`, CORE-FMT-001) for BlueSheet: apply the theme of a theme
//! file (or of another document, workbook or presentation) to the workbook, and
//! save the workbook's theme as a theme file.
//!
//! The workbook's theme part (ECMA-376 Part 1, §14.2.7, reached from the workbook
//! part §12.3.23 through a theme relationship) is kept as an opaque part; applying a
//! theme replaces its bytes (or adds the part) and the colour scheme the cells
//! resolve theme colours with (§20.1.6.2 clrScheme). One undo step.

use super::{SheetEngine, UndoEntry};
use crate::variant::{thmx_package, CT_THEME, REL_THEME};
use crate::{EngineError, Result};
use bo_model::sheet::{OpaquePart, OpaqueRel, Workbook};

/// Name of the theme part added to a workbook that has none.
const THEME_PART: &str = "/xl/theme/theme1.xml";

/// Index of the theme part of `wb` among its opaque parts.
fn part_index(wb: &Workbook) -> Option<usize> {
    let rel = wb
        .opaque
        .workbook_rels
        .iter()
        .find(|r| r.rel_type == REL_THEME && !r.external)?;
    wb.opaque
        .parts
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(&rel.target))
}

/// The bytes of the workbook's theme part.
pub(super) fn theme_bytes(wb: &Workbook) -> Option<&[u8]> {
    part_index(wb).map(|i| wb.opaque.parts[i].data.as_slice())
}

/// The workbook's theme part, parsed.
pub(super) fn parsed_theme(wb: &Workbook) -> Option<bo_model::slide::Theme> {
    bo_drawingml::theme::parse_theme(theme_bytes(wb)?, THEME_PART).ok()
}

/// Make `xml` the theme part of the workbook, a new one if it has none.
pub(super) fn put_theme_part(wb: &mut Workbook, xml: Vec<u8>) {
    if let Some(i) = part_index(wb) {
        wb.opaque.parts[i].data = xml;
        return;
    }
    let mut name = THEME_PART.to_owned();
    let mut n = 1;
    while (wb.opaque.parts.iter()).any(|p| p.name.eq_ignore_ascii_case(&name)) {
        n += 1;
        name = format!("/xl/theme/theme{n}.xml");
    }
    let mut k = wb.opaque.workbook_rels.len() + 1;
    while (wb.opaque.workbook_rels.iter()).any(|r| r.id == format!("rIdTheme{k}")) {
        k += 1;
    }
    wb.opaque.parts.push(OpaquePart {
        name: name.clone(),
        content_type: Some(CT_THEME.into()),
        data: xml,
    });
    // ECMA-376 Part 1, §14.2.7: workbook → theme relationship.
    wb.opaque.workbook_rels.push(OpaqueRel {
        id: format!("rIdTheme{k}"),
        rel_type: REL_THEME.into(),
        target: name,
        external: false,
    });
}

/// Gives a workbook without a theme part the theme its shapes are drawn with, so that other
/// programs show the same colours.
pub(super) fn add_default_theme(wb: &mut Workbook) {
    if part_index(wb).is_some() {
        return;
    }
    let Some(theme) = super::shape_theme(wb) else {
        return;
    };
    let xml = bo_drawingml::theme::write_theme(&theme);
    wb.theme = bo_xlsx::theme_colors(&xml);
    put_theme_part(wb, xml);
}

/// Whether `wb` has a shape or diagram made or changed here; those use the theme.
pub(super) fn has_own_drawings(wb: &Workbook) -> bool {
    wb.sheets.iter().any(|ws| {
        ws.shape_groups.iter().any(|g| !g.in_file) || ws.diagrams.iter().any(|d| d.xml.is_some())
    })
}

/// Give the fonts that follow the theme (§18.8.35 `scheme`) the typefaces of `theme`.
fn follow_theme_fonts(wb: &mut Workbook, theme: &bo_model::slide::Theme) {
    let face = |c: &bo_model::slide::FontCollection| {
        Some(c.latin.typeface.trim().to_owned()).filter(|n| !n.is_empty())
    };
    let (major, minor) = (face(&theme.fonts.major), face(&theme.fonts.minor));
    for f in &mut wb.styles.fonts {
        let name = match f.scheme.as_deref() {
            Some("major") => &major,
            Some("minor") => &minor,
            _ => continue,
        };
        if name.is_some() {
            f.name.clone_from(name);
        }
    }
}

impl SheetEngine {
    /// Index of the workbook's theme part among the opaque parts.
    fn theme_part(&self) -> Result<Option<usize>> {
        Ok(part_index(self.wb()?))
    }

    /// The workbook's theme as a `.thmx` package; [`EngineError::Unsupported`]
    /// (`noTheme`) when the workbook has no theme part.
    pub fn theme_file(&self) -> Result<Vec<u8>> {
        let i = self
            .theme_part()?
            .ok_or_else(|| EngineError::Unsupported("noTheme".into()))?;
        thmx_package(&self.wb()?.opaque.parts[i].data)
    }

    /// Apply the theme of `bytes` (a `.thmx`, or a `.docx` / `.xlsx` / `.pptx` of any
    /// variant). Returns `false` when the file holds no usable theme.
    pub fn apply_theme_file(&mut self, bytes: &[u8]) -> Result<bool> {
        let Some(xml) = crate::theme_file::theme_xml_of(bytes) else {
            return Ok(false);
        };
        self.set_theme_xml(xml)
    }

    /// Make `xml` the workbook's theme part (one undo step); `false` without a colour scheme.
    pub(super) fn set_theme_xml(&mut self, xml: Vec<u8>) -> Result<bool> {
        let Some(colors) = bo_xlsx::theme_colors(&xml) else {
            return Ok(false);
        };
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let before = Box::new(wb.clone());
        put_theme_part(wb, xml);
        wb.theme = Some(colors);
        if let Some(theme) = parsed_theme(wb) {
            follow_theme_fonts(wb, &theme);
        }
        self.live.rebuild(wb);
        self.invalidate(None);
        self.push_undo(UndoEntry::Workbook(before));
        Ok(true)
    }
}
