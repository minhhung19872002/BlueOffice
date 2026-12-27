//! Before the whole app ends by itself (restart into an update) every document window is asked,
//! one after the other: the page shows its unsaved-changes question and answers. One "Cancel",
//! or a page that does not react, keeps the app running.
// Only the updater ends the app this way.
#![cfg_attr(not(feature = "updater"), allow(dead_code))]

use crate::windows::DocWindows;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tauri::{Emitter, Manager};

/// May this window go? Asks the user when it has unsaved changes.
const MAY_LEAVE: &str = "app-may-leave";
/// Every window may go: the last work of this one (a hosted session saves its version).
const LEAVING: &str = "app-leaving";
/// The app stays after all.
const STAY: &str = "app-stay";
/// A page reacts at once, before it asks the user.
const REACTS: Duration = Duration::from_secs(5);
const LAST_WORK: Duration = Duration::from_secs(10);

/// What a page said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Answer {
    /// The request arrived; the user may take any time.
    Seen,
    Yes,
    No,
}

/// Requests on their way, by window.
#[derive(Default)]
pub(crate) struct LeaveRequests(Mutex<HashMap<String, Sender<Answer>>>);

impl LeaveRequests {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Sender<Answer>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self, window: &str) -> Receiver<Answer> {
        let (send, receive) = channel();
        self.lock().insert(window.to_owned(), send);
        receive
    }

    fn answer(&self, window: &str, answer: Answer) {
        if let Some(s) = self.lock().get(window) {
            let _ = s.send(answer);
        }
    }

    /// The window was closed: nothing of it is left to ask about.
    pub(crate) fn closed(&self, window: &str) {
        if let Some(s) = self.lock().remove(window) {
            let _ = s.send(Answer::Yes);
        }
    }
}

/// `true` for "yes". Without a sign of life within `reacts` the answer is no: work in a page
/// that hangs must not be thrown away.
fn wait(answers: &Receiver<Answer>, reacts: Duration) -> bool {
    match answers.recv_timeout(reacts) {
        Ok(Answer::Yes) => true,
        Ok(Answer::Seen) => loop {
            match answers.recv() {
                Ok(Answer::Seen) => {}
                Ok(a) => return a == Answer::Yes,
                Err(_) => return false,
            }
        },
        Ok(Answer::No) | Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => false,
    }
}

/// The answer of a page.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn leave_answer(window: tauri::WebviewWindow, answer: Answer) {
    window
        .state::<LeaveRequests>()
        .answer(window.label(), answer);
}

/// The app goes on: the windows take input again.
pub(crate) fn stay(app: &tauri::AppHandle) {
    for w in app.state::<DocWindows>().all() {
        let _ = app.emit_to(w.as_str(), STAY, ());
    }
}

/// Asks every document window. `true`: all may go, and did their last work.
pub(crate) async fn all_may_leave(app: tauri::AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let requests = app.state::<LeaveRequests>();
        let windows = app.state::<DocWindows>().all();
        for w in &windows {
            if app.get_webview_window(w).is_none() {
                continue;
            }
            let answers = requests.open(w);
            if app.emit_to(w.as_str(), MAY_LEAVE, ()).is_err() || !wait(&answers, REACTS) {
                stay(&app);
                return false;
            }
        }
        let last: Vec<_> = windows
            .iter()
            .filter(|w| app.get_webview_window(w).is_some())
            .map(|w| {
                let answers = requests.open(w);
                let _ = app.emit_to(w.as_str(), LEAVING, ());
                answers
            })
            .collect();
        for answers in last {
            let _ = answers.recv_timeout(LAST_WORK);
        }
        true
    })
    .await
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn only_a_yes_lets_a_window_go() {
        let r = LeaveRequests::default();
        let a = r.open("main");
        r.answer("main", Answer::Seen);
        r.answer("main", Answer::Yes);
        assert!(wait(&a, SHORT));
        let a = r.open("main");
        r.answer("main", Answer::Seen);
        r.answer("doc-1", Answer::Yes);
        r.answer("main", Answer::No);
        assert!(!wait(&a, SHORT));
    }

    #[test]
    fn a_page_that_hangs_keeps_the_app() {
        let r = LeaveRequests::default();
        assert!(!wait(&r.open("main"), SHORT));
    }

    #[test]
    fn a_window_closed_during_the_question_does_not_hold_the_others() {
        let r = LeaveRequests::default();
        let a = r.open("doc-1");
        r.answer("doc-1", Answer::Seen);
        r.closed("doc-1");
        assert!(wait(&a, SHORT));
    }
}
