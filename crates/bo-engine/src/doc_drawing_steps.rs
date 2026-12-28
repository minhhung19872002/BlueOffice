//! Commands on the drawing object at the selection while the text of a shape is being typed.
//!
//! The text of an open shape is a document of its own with its own undo steps
//! ([`crate::textbox`]). A command on the shape changes the main document, so the text typed so
//! far is recorded there first and the shape is opened again after it, the caret where it was:
//! undo then takes the steps back in the order they were made, and text typed later has the
//! fill and effects the command gave it.
//!
//! `{"cmd":"drawingSteps","steps":[…]}` runs several such commands as one undo step and stops at
//! the first that fails.

use crate::{EngineError, Result};
use serde_json::{json, Value};

/// `v` changes a drawing object of the document (its queries do not).
pub(crate) fn changes_drawing(v: &Value) -> bool {
    let name = v.get("cmd").and_then(Value::as_str).unwrap_or_default();
    if name.ends_with("Info") || name.contains("Preview") {
        return false;
    }
    matches!(name, "setDrawingLayout" | "editDrawingPoint")
        || crate::doc_picstyle::PicStyleCommand::parse(v).is_some()
        || crate::doc_shapestyle::ShapeStyleCommand::parse(v).is_some()
        || crate::picture_tools::PictureCommand::parse(v).is_some()
}

impl crate::Engine {
    /// Answer of `drawingSteps`, or of a drawing command while the text of a shape is open;
    /// `None`: another command.
    pub(crate) fn doc_drawing_steps_command(
        &mut self,
        v: &Value,
        now: Option<f64>,
    ) -> Result<Option<String>> {
        if self.pres.is_some() {
            return Ok(None);
        }
        let many = v.get("cmd").and_then(Value::as_str) == Some("drawingSteps");
        let steps: Vec<Value> = if many {
            let steps = v.get("steps").and_then(Value::as_array);
            let steps = steps.ok_or_else(|| EngineError::BadCommand("steps".into()))?;
            if steps.is_empty() || !steps.iter().all(changes_drawing) {
                return Err(EngineError::BadCommand("steps".into()));
            }
            steps.clone()
        } else if self.open_box_place().is_some() && changes_drawing(v) {
            vec![v.clone()]
        } else {
            return Ok(None);
        };
        let open = self.open_box_place();
        self.close_text_box()?;
        let depth = self.session().map_or(0, bo_edit::Session::history_len);
        let mut last = json!({});
        let mut dirty = std::collections::BTreeSet::new();
        for mut step in steps {
            if let (Some(ms), Some(o)) = (now, step.as_object_mut()) {
                o.insert("now".into(), json!(ms));
            }
            last = serde_json::from_str(&self.command_json(&step.to_string())?)
                .map_err(|e| EngineError::BadCommand(e.to_string()))?;
            let pages = last.get("dirty").and_then(Value::as_array);
            dirty.extend(pages.into_iter().flatten().filter_map(Value::as_u64));
            if last.get("error").is_some_and(|e| !e.is_null()) {
                break;
            }
        }
        if many {
            if let Some(s) = self.session.as_mut() {
                s.merge_history_since(depth);
            }
        }
        if let Some(place) = open {
            if let Some(r) = self.open_box_again(place)? {
                // Where the caret is and what the ribbon shows; the rest is the command's answer.
                let r =
                    serde_json::to_value(&r).map_err(|e| EngineError::BadCommand(e.to_string()))?;
                if let (Some(to), Value::Object(from)) = (last.as_object_mut(), r) {
                    for (k, v) in from {
                        if !matches!(k.as_str(), "error" | "dirty" | "review") {
                            to.insert(k, v);
                        }
                    }
                }
            }
        }
        last["dirty"] = json!(dirty);
        Ok(Some(last.to_string()))
    }
}
