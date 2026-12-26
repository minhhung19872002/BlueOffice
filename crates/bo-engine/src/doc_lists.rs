//! Lists of a document as JSON commands (DOC-LIST-001, DOC-STYLE-001): the definition of the
//! list at the caret or of a list style, changing it, and list (numbering) styles.
//!
//! ECMA-376 Part 1: §17.9.1 abstractNum, §17.9.6 lvl, §17.9.27 styleLink, §17.9.21
//! numStyleLink.

use crate::edit::EditResult;
use crate::{EngineError, Result};
use bo_edit::ListLevelSpec;
use serde::{Deserialize, Serialize};

/// A list command.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ListCommand {
    /// The list at the caret, or the levels of list style `style` → `listDef`.
    ListDefinition {
        /// List style id.
        #[serde(default)]
        style: Option<String>,
    },
    /// Change the list at the caret (all its paragraphs), or list style `style`.
    ChangeList {
        /// The nine levels.
        levels: Vec<ListLevelSpec>,
        /// List style id.
        #[serde(default)]
        style: Option<String>,
    },
    /// New list style (→ `listDef.style`).
    DefineListStyle {
        /// Display name.
        name: String,
        /// The levels.
        levels: Vec<ListLevelSpec>,
        /// The touched paragraphs join it.
        #[serde(default)]
        apply: bool,
    },
    /// The touched paragraphs take a list style.
    ApplyListStyle {
        /// List style id.
        id: String,
    },
}

/// Answer of [`ListCommand`]: `levels` is empty when the caret is in no list.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListDef {
    /// Level of the caret's paragraph, 0-based.
    pub level: u8,
    /// The levels.
    pub levels: Vec<ListLevelSpec>,
    /// The list style asked for or made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// The document's list styles.
    pub styles: Vec<ListStyleName>,
}

/// A list style of the document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListStyleName {
    /// Style id.
    pub id: String,
    /// Display name.
    pub name: String,
}

const NAMES: &[&str] = &[
    "listDefinition",
    "changeList",
    "defineListStyle",
    "applyListStyle",
];

impl ListCommand {
    /// Parses a JSON command when it is a list command.
    pub fn parse(v: &serde_json::Value) -> Option<ListCommand> {
        let c = v.get("cmd")?.as_str()?;
        if !NAMES.contains(&c) {
            return None;
        }
        serde_json::from_value(v.clone()).ok()
    }
}

impl crate::Engine {
    /// Runs a list command. Failures are reported in `error`.
    pub fn doc_list_command(&mut self, cmd: ListCommand) -> Result<EditResult> {
        if self.pres.is_some() {
            return Err(EngineError::BadCommand("not a document".into()));
        }
        let read_only = self.sec.read_only;
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let edits = !matches!(cmd, ListCommand::ListDefinition { .. });
        let mut style = None;
        let res: std::result::Result<(), String> = if edits && read_only {
            Err(crate::security::READ_ONLY.into())
        } else if edits && s.forms_locked() {
            Err("protected".into())
        } else {
            match cmd {
                ListCommand::ListDefinition { style: id } => {
                    style = id;
                    Ok(())
                }
                ListCommand::ChangeList { levels, style: id } => {
                    let r = match (&id, s.list_at_caret()) {
                        (Some(id), _) => s.change_list_style(id, &levels),
                        (None, Some((num, ..))) => s.change_list(num, &levels),
                        (None, None) => {
                            Err(bo_edit::EditError::Unsupported("not in a list".into()))
                        }
                    };
                    style = id;
                    r.map(|_| ())
                }
                ListCommand::DefineListStyle {
                    name,
                    levels,
                    apply,
                } => s
                    .define_list_style(&name, &levels, apply)
                    .map(|id| style = Some(id)),
                ListCommand::ApplyListStyle { id } => s.apply_list_style(&id).map(|_| ()),
            }
            .map_err(|e| match e {
                bo_edit::EditError::Unsupported(k) => k,
                other => other.to_string(),
            })
        };
        let mut error = res.err();
        let mut def = ListDef {
            styles: s
                .doc()
                .styles
                .styles
                .iter()
                .filter(|s| s.kind == bo_model::StyleKind::Numbering && s.ppr.num.is_some())
                .map(|s| ListStyleName {
                    id: s.id.clone(),
                    name: if s.name.is_empty() {
                        s.id.clone()
                    } else {
                        s.name.clone()
                    },
                })
                .collect(),
            ..ListDef::default()
        };
        if let Some(id) = style {
            match s.list_style_levels(&id) {
                Ok(l) => def.levels = l,
                Err(_) if error.is_none() => error = Some("noStyle".into()),
                Err(_) => {}
            }
            def.style = Some(id);
        } else if let Some((_, level, levels)) = s.list_at_caret() {
            def.level = level;
            def.levels = levels;
        }
        let dirty = self.relayout()?;
        let mut r = self.story_result(dirty, error)?;
        r.list_def = Some(Box::new(def));
        if edits {
            r.collab = self.collab_after_edit();
        }
        Ok(r)
    }
}
