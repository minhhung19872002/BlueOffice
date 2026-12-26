//! Merge rules in the editor (DOC-MERGE-001): the list of the document's rules, removing one,
//! and the marks the view draws where a rule shows nothing in the text (SKIPIF, NEXTIF, NEXT,
//! SET, ASK; ECMA-376 Part 1, §17.16.5). The marks are never printed or saved.

use crate::edit::EditResult;
use crate::{EngineError, Result};
use serde::{Deserialize, Serialize};

/// A command on the document's merge rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum RuleListCommand {
    /// The rules → `mergeOut.rules`; the view marks them from now on.
    MergeRules,
    /// Remove the rule that is field `nth` of paragraph `para`.
    MergeRemoveRule {
        /// Body paragraph id.
        para: usize,
        /// Field of the paragraph.
        nth: usize,
    },
}

impl RuleListCommand {
    /// Parses a JSON command when it is one of these.
    pub fn parse(v: &serde_json::Value) -> Option<RuleListCommand> {
        let c = v.get("cmd")?.as_str()?;
        if !matches!(c, "mergeRules" | "mergeRemoveRule") {
            return None;
        }
        serde_json::from_value(v.clone()).ok()
    }
}

/// Mark of a rule on a page (points).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RuleMark {
    /// Where the rule is in the line.
    pub x: f32,
    /// Top of the line.
    pub y: f32,
    /// Height of the line.
    pub h: f32,
    /// Body paragraph id.
    pub p: usize,
    /// Index offset in it.
    pub o: usize,
    /// Field kind (`SKIPIF`).
    pub kind: String,
    /// The instruction.
    pub code: String,
}

impl crate::Engine {
    /// Runs a command on the merge rules. Failures are reported in `error`.
    pub fn merge_rule_list_command(&mut self, cmd: RuleListCommand) -> Result<EditResult> {
        let first = !self.rules_shown();
        self.show_rules = true;
        let mut error = None;
        let mut dirty = Vec::new();
        let mut changed = false;
        if let RuleListCommand::MergeRemoveRule { para, nth } = cmd {
            self.close_header_footer()?;
            self.close_note()?;
            self.close_text_box()?;
            let locked = self.sec.read_only;
            let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
            if locked {
                error = Some(crate::security::READ_ONLY.to_owned());
            } else if s.forms_locked() {
                error = Some("protected".to_owned());
            } else {
                match s.remove_merge_rule(para, nth) {
                    Ok(_) => changed = true,
                    Err(e) => error = Some(e.to_string()),
                }
            }
            dirty = self.relayout()?;
        }
        if first {
            dirty = (0..self.layout.document().pages.len()).collect();
        }
        let mut r = if changed {
            self.edit_result(dirty, (None, None, None), None)?
        } else {
            let mut r = self.query_result()?;
            r.dirty.extend(dirty);
            r
        };
        r.error = error;
        if changed {
            r.collab = self.collab_after_edit();
        }
        let out = r.merge_out.get_or_insert_with(Default::default);
        out.rules = self.session.as_ref().map(bo_edit::Session::merge_rules);
        Ok(r)
    }

    /// Rules are marked while a data source is attached, or once they were listed.
    fn rules_shown(&self) -> bool {
        self.show_rules || self.merge.is_some()
    }

    /// Marks of page `index`; none while a record is previewed.
    pub(crate) fn merge_rule_marks(&self, index: usize) -> Vec<RuleMark> {
        if !self.rules_shown() || self.merge_preview.is_some() {
            return Vec::new();
        }
        let Some(s) = self.session.as_ref() else {
            return Vec::new();
        };
        s.merge_rules()
            .into_iter()
            .filter(|r| r.hidden)
            .filter_map(|r| {
                let pos = bo_edit::Pos::new(r.para, r.at);
                let c = crate::nav::caret_rect(self.layout.document(), pos)?;
                (c.page == index).then_some(RuleMark {
                    x: c.x,
                    y: c.y,
                    h: c.h,
                    p: r.para,
                    o: r.at,
                    kind: r.kind,
                    code: r.code,
                })
            })
            .collect()
    }
}
