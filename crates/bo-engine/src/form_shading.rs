//! Developer › Form Fields › Shade fields (ECMA-376 Part 1, §17.15.1 doNotShadeFormData):
//! whether the results of legacy form fields are drawn on grey.

use crate::edit::EditResult;
use crate::{EngineError, Result};
use serde_json::Value;

/// `{"cmd":"setFormShading","on":bool}`.
pub(crate) fn parse(v: &Value) -> Option<bool> {
    (v.get("cmd")?.as_str()? == "setFormShading").then(|| v.get("on")?.as_bool())?
}

impl crate::Engine {
    /// Shade form fields or not (one undo step); refused (`protected`) while an editing
    /// restriction is enforced.
    pub(crate) fn doc_form_shading(&mut self, on: bool) -> Result<EditResult> {
        let read_only = self.sec.read_only;
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let error = if read_only {
            Some(crate::security::READ_ONLY.to_owned())
        } else if s.protection().is_some_and(|p| p.enforced) {
            Some("protected".to_owned())
        } else {
            s.set_form_shading(on).err().map(|e| e.to_string())
        };
        let dirty = self.relayout()?;
        let mut r = self.story_result(dirty, error)?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }
}
