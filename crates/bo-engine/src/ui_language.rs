//! The language of the interface (`{"cmd":"setUiLanguage","language":"en-US"}`): texts that charts
//! generate follow it (keys of a waterfall, names of trend lines). They are only drawn: the file
//! keeps none of them, so everybody in a shared document sees them in their own language.

use bo_sheet::numfmt::{set_interface_language, Locale};

/// The language a `setUiLanguage` command asks for.
pub(crate) fn asked(v: &serde_json::Value) -> Option<&str> {
    (v.get("cmd")?.as_str()? == "setUiLanguage")
        .then(|| v.get("language")?.as_str())
        .flatten()
}

/// Take `tag` over; whether the generated texts change.
pub(crate) fn switch(tag: &str) -> bool {
    let before = Locale::of_interface();
    set_interface_language(tag);
    before != Locale::of_interface()
}

impl crate::Engine {
    /// BlueDoc speaks `tag`: the pages are drawn again when that changes a text.
    pub(crate) fn doc_ui_language(&mut self, tag: &str) -> crate::Result<crate::EditResult> {
        let changed = switch(tag);
        let s = self
            .session
            .as_ref()
            .ok_or(crate::EngineError::NoDocument)?;
        let mut dirty = Vec::new();
        if changed {
            self.smartart_png.clear();
            self.smartart_png.refresh(s.doc(), &mut self.fonts);
            for c in &mut self.doc_display {
                c.take();
            }
            dirty = (0..self.doc_display.len()).collect();
        }
        let mut r = self.query_result()?;
        r.dirty = dirty;
        Ok(r)
    }
}
