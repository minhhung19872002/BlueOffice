//! INCLUDETEXT / INCLUDEPICTURE from a file the user picked (DOC-FIELD-002; ECMA-376 Part 1,
//! §17.16.5). The host hands the bytes over; the engine never opens a file or an address a
//! field names (docs/deploy/security.md §8.1).

use crate::edit::EditResult;
use crate::{Engine, EngineError, Result};
use base64::Engine as _;
use serde::Deserialize;

/// What is included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IncludeKind {
    /// Text of a document.
    Text,
    /// A picture.
    Picture,
}

/// `includeFile`: content of a picked file as a field's result.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct IncludeCommand {
    /// Text or picture.
    pub kind: IncludeKind,
    /// File name (the folder is not kept).
    pub name: String,
    /// File bytes, base64.
    pub data: String,
    /// Only this bookmark of the file (text).
    #[serde(default)]
    pub bookmark: Option<String>,
}

impl IncludeCommand {
    /// Parses a JSON command when it is `includeFile`.
    pub fn parse(v: &serde_json::Value) -> Option<IncludeCommand> {
        if v.get("cmd")?.as_str()? != "includeFile" {
            return None;
        }
        serde_json::from_value(v.clone()).ok()
    }
}

impl Engine {
    /// The document in `bytes`, read with this engine's fonts.
    fn read_other(&mut self, bytes: &[u8], name: &str) -> Result<bo_model::Document> {
        let mut e = Engine {
            fonts: std::mem::take(&mut self.fonts),
            ..Engine::default()
        };
        let opened = e.open(bytes, name);
        let doc = e.document().cloned();
        self.fonts = std::mem::take(&mut e.fonts);
        opened?;
        doc.ok_or_else(|| EngineError::Unsupported(name.to_owned()))
    }

    /// Runs `includeFile`. Refusals are reported in `error`.
    pub fn include_file_command(&mut self, cmd: &IncludeCommand) -> Result<EditResult> {
        if self.pres.is_some() || self.session.is_none() {
            return Err(EngineError::NoDocument);
        }
        self.close_header_footer()?;
        self.close_note()?;
        self.close_text_box()?;
        let refused = if self.sec.read_only {
            Some(crate::security::READ_ONLY)
        } else if self
            .session
            .as_ref()
            .is_some_and(bo_edit::Session::forms_locked)
        {
            Some("protected")
        } else {
            None
        };
        if let Some(e) = refused {
            let mut r = self.query_result()?;
            r.error = Some(e.into());
            return Ok(r);
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cmd.data.as_bytes())
            .map_err(|e| EngineError::BadCommand(e.to_string()))?;
        let error = match cmd.kind {
            IncludeKind::Text => match self.read_other(&bytes, &cmd.name) {
                Ok(from) => {
                    let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
                    s.include_text(&from, &cmd.name, cmd.bookmark.as_deref())
                        .err()
                        .map(|e| match e {
                            bo_edit::EditError::Unsupported(k) => k,
                            other => other.to_string(),
                        })
                }
                Err(e) => Some(e.to_string()),
            },
            IncludeKind::Picture => self.include_picture(bytes, &cmd.name)?,
        };
        let dirty = self.relayout()?;
        let mut r = self.edit_result(dirty, (None, None, None), error)?;
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    fn include_picture(&mut self, bytes: Vec<u8>, name: &str) -> Result<Option<String>> {
        let bad = |e: bo_edit::EditError| EngineError::BadCommand(e.to_string());
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let depth = s.history_len();
        s.remove_included_picture().map_err(bad)?;
        let error = match self.insert_image(bytes, name) {
            Ok(r) => r.error,
            Err(e) => Some(e.to_string()),
        };
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let error = match error {
            None => s.wrap_included_picture(name).err().map(|e| e.to_string()),
            e => e,
        };
        if error.is_some() {
            while s.history_len() > depth {
                s.undo();
            }
        } else {
            s.merge_history_since(depth);
        }
        Ok(error)
    }
}
