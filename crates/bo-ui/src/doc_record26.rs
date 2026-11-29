//! BlueDoc round 26: View › Macros › Record Macro… records what the user does — typed text
//! and keys, the interface commands run, and the JSON commands dialogs send to the engine —
//! as the reference's recorder does (keyboard and commands, not the mouse), so the macro can
//! run again. A child module of `doc_view`; the window adds its own events.
use super::DocView;
use serde_json::Value;

/// The macro being recorded.
#[derive(Default)]
pub(crate) struct Recorder {
    /// Events recorded, in order.
    events: Vec<Value>,
    /// Pause Recording is on.
    paused: bool,
    /// Inside a recorded event: what it runs is not recorded again.
    depth: u32,
}

/// The pending record of a JSON command: the command and the undo history length before it.
pub(crate) type Pending = Option<(Value, usize)>;

impl DocView {
    /// Start recording a macro (forgets one not stopped).
    pub fn start_recording(&mut self) {
        self.recorder = Some(Box::default());
    }

    /// `Some(paused)` while a macro is being recorded.
    pub fn recording(&self) -> Option<bool> {
        self.recorder.as_ref().map(|r| r.paused)
    }

    /// Pause Recording / Resume Recorder.
    pub fn pause_recording(&mut self, paused: bool) {
        if let Some(r) = self.recorder.as_mut() {
            r.paused = paused;
        }
    }

    /// Stop Recording: the events recorded.
    pub fn stop_recording(&mut self) -> Option<Vec<Value>> {
        self.recorder.take().map(|r| r.events)
    }

    /// Record an event of the window (typed text, a key, a command id) and keep what it runs
    /// out of the record until [`DocView::end_recorded`]. `false`: not recording.
    pub fn begin_recorded(&mut self, event: Value) -> bool {
        let Some(r) = self.recorder.as_mut() else {
            return false;
        };
        if r.depth == 0 && !r.paused {
            r.events.push(event);
        }
        r.depth += 1;
        true
    }

    /// The end of an event [`DocView::begin_recorded`] returned `true` for.
    pub fn end_recorded(&mut self) {
        if let Some(r) = self.recorder.as_mut() {
            r.depth = r.depth.saturating_sub(1);
        }
    }

    fn history(&self) -> usize {
        self.engine
            .session()
            .map_or(0, bo_edit::Session::history_len)
    }

    /// Before running the JSON command `v` (a dialog's): what to record if it changes the
    /// document.
    pub(crate) fn rec_before_json(&self, v: &Value) -> Pending {
        self.recorder
            .as_ref()
            .filter(|r| !r.paused && r.depth == 0)?;
        Some((v.clone(), self.history()))
    }

    /// After the command ran: keep it when it added an undo step.
    pub(crate) fn rec_after(&mut self, pending: Pending) {
        let Some((v, before)) = pending else {
            return;
        };
        if self.history() != before {
            if let Some(r) = self.recorder.as_mut() {
                r.events.push(v);
            }
        }
    }
}
