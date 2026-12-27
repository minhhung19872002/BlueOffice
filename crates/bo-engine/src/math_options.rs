//! Equation Options of BlueDoc (`docs/parity/BACKLOG.md` CORE-MATH-011): the equation settings of the
//! document (ECMA-376 Part 1, §22.1.2.62 mathPr) and whether typed equations are built up.

use crate::edit::EditResult;
use crate::{EngineError, Result};
use bo_model::MathSettings;
use serde::Serialize;

/// Answer to `mathOptions`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MathOptions {
    /// The settings of the document.
    pub settings: MathSettings,
    /// Typed equations are built up at a space.
    pub auto_build: bool,
    /// Math fonts to choose from.
    pub fonts: Vec<String>,
}

impl crate::Engine {
    pub(crate) fn math_options(&mut self) -> Option<MathOptions> {
        let settings = self.session.as_ref()?.doc().design.math.clone();
        let mut fonts = vec!["Cambria Math".to_owned()];
        for f in self.font_choices() {
            if f.name.ends_with(" Math") && !fonts.contains(&f.name) {
                fonts.push(f.name);
            }
        }
        if !fonts.contains(&settings.font) {
            fonts.push(settings.font.clone());
        }
        Some(MathOptions {
            settings,
            auto_build: !self.math_by_hand,
            fonts,
        })
    }

    /// Change the settings (one undo step); refused while the document is protected.
    pub(crate) fn set_math_options(
        &mut self,
        settings: &MathSettings,
        auto_build: bool,
    ) -> Result<EditResult> {
        self.math_by_hand = !auto_build;
        let read_only = self.sec.read_only;
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let error = if s.doc().design.math == *settings {
            None
        } else if read_only {
            Some(crate::security::READ_ONLY.to_owned())
        } else if s.protection().is_some_and(|p| p.enforced) {
            Some("protected".to_owned())
        } else {
            s.set_math_settings(&settings.clone().checked())
                .err()
                .map(|e| e.to_string())
        };
        let dirty = self.relayout()?;
        let mut r = self.story_result(dirty, error)?;
        self.math_decorate(&mut r);
        r.collab = self.collab_after_edit();
        Ok(r)
    }
}
