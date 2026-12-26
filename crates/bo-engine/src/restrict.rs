//! Restricted editing holds for every command (CORE-SEC-001, DOC-FORM-001; ECMA-376 Part 1,
//! §17.15.1.29 documentProtection).
//!
//! `command_inner` applies an edit of the main text and takes it back when it left the regions
//! the user may edit. Styles, bookmarks, page design, citations, … come in by other ways: here
//! each command is watched as a whole. Headers, notes and text boxes are edited in sessions of
//! their own, whose changes are only recorded when they close, so they do not open at all.

use crate::edit::{Command, EditResult};
use crate::Engine;
use bo_edit::Session;

/// The state of the document before a command.
struct Before {
    history: usize,
    version: u64,
    skeleton: u64,
}

impl Engine {
    /// The document cannot be changed freely: a read-only file, restricted editing (read-only
    /// or comments only, with the regions left open), or a form being filled in.
    pub(crate) fn stories_closed(&self) -> bool {
        self.editing_restricted() || self.session.as_ref().is_some_and(Session::forms_locked)
    }

    /// Read-only, or restricted to regions or to comments.
    pub(crate) fn editing_restricted(&self) -> bool {
        self.sec.read_only || self.sec.regions_enforced() || self.doc_restricted().is_some()
    }

    fn before_command(&mut self) -> crate::Result<Option<Before>> {
        if self.session.is_none() || !self.stories_closed() {
            return Ok(None);
        }
        // Opened before the restriction started: what was typed there stays.
        self.close_text_box()?;
        self.close_header_footer()?;
        self.close_note()?;
        let comments = self.doc_restricted() == Some(true);
        let Some(s) = self.session.as_ref() else {
            return Ok(None);
        };
        let version = s.version();
        let known = self.sec.skeleton.filter(|k| k.0 == version).map(|k| k.1);
        let skeleton =
            known.unwrap_or_else(|| crate::perm::skeleton_for(s.doc(), &self.identity, comments));
        Ok(Some(Before {
            history: s.history_len(),
            version,
            skeleton,
        }))
    }

    /// Take back what the command changed when it may not; the reason, then. `forms`: refuse
    /// every change while a form is filled in (the command does not go through
    /// [`crate::forms::gate`]).
    fn after_command(&mut self, b: &Before, forms: bool) -> Option<&'static str> {
        if !self.stories_closed() {
            return None; // The restriction was lifted.
        }
        let locked = self.session.as_ref().is_some_and(Session::forms_locked);
        let comments = self.doc_restricted() == Some(true);
        let restricted = self.editing_restricted();
        let s = self.session.as_mut()?;
        if s.version() == b.version || s.history_len() <= b.history {
            return None;
        }
        let allowed = if restricted {
            !self.sec.read_only
                && s.edits_text_only(b.history, comments)
                && crate::perm::skeleton_for(s.doc(), &self.identity, comments) == b.skeleton
        } else {
            !(forms && locked)
        };
        if allowed {
            return None;
        }
        while s.history_len() > b.history && s.discard_last() {}
        self.sec.skeleton = restricted.then(|| (s.version(), b.skeleton));
        Some(if restricted {
            self.sec.refusal()
        } else {
            crate::forms::PROTECTED
        })
    }

    /// The restriction started with this command: the next typed character is an undo step of its
    /// own. Joined to the word typed before, it would not be seen as a change to take back.
    fn end_run_when_closed(&mut self) {
        if self.stories_closed() {
            if let Some(s) = self.session.as_mut() {
                s.end_typing();
            }
        }
    }

    fn refused(&mut self, reason: &str) -> crate::Result<EditResult> {
        let dirty = self.relayout()?;
        let mut r = self.edit_result(dirty, (None, None, None), Some(reason.to_owned()))?;
        // Nothing is left to share, but the co-authoring state follows the version.
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Run a JSON command and return the [`EditResult`] as JSON. Besides the command
    /// fields the object may carry `now` (Unix milliseconds): the host clock used to date
    /// new revisions and comments (browser WASM has no clock of its own).
    pub fn command_json(&mut self, json: &str) -> crate::Result<String> {
        let Some(before) = self.before_command()? else {
            let out = self.command_json_free(json);
            self.end_run_when_closed();
            return out;
        };
        let v: serde_json::Value = serde_json::from_str(json)
            .map_err(|e| crate::EngineError::BadCommand(e.to_string()))?;
        if crate::security::SecurityCommand::parse(&v).is_some() {
            return self.command_json_free(json);
        }
        // Commands of the main bridge know what a form allows.
        let forms = serde_json::from_value::<Command>(v).is_err();
        let hold = std::mem::replace(&mut self.collab_hold, true);
        let out = self.command_json_free(json);
        self.collab_hold = hold;
        let refused = self.after_command(&before, forms);
        let out = out?;
        if let Some(reason) = refused {
            let r = self.refused(reason)?;
            return Ok(serde_json::to_string(&r).unwrap_or_default());
        }
        let Some(change) = self.collab_after_edit() else {
            return Ok(out);
        };
        let mut v: serde_json::Value = serde_json::from_str(&out).unwrap_or_default();
        if let (Some(o), Ok(c)) = (v.as_object_mut(), serde_json::to_value(change)) {
            o.insert("collab".into(), c);
        }
        Ok(v.to_string())
    }

    /// Run a command.
    pub fn command(&mut self, cmd: Command) -> crate::Result<EditResult> {
        let Some(before) = self.before_command()? else {
            let out = self.command_at(cmd, None);
            self.end_run_when_closed();
            return out;
        };
        let hold = std::mem::replace(&mut self.collab_hold, true);
        let out = self.command_at(cmd, None);
        self.collab_hold = hold;
        let refused = self.after_command(&before, false);
        let mut out = out?;
        if let Some(reason) = refused {
            return self.refused(reason);
        }
        out.collab = self.collab_after_edit();
        Ok(out)
    }
}
