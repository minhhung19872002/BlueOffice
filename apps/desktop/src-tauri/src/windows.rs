//! One engine per window: every document window of the app edits its own document.
//!
//! Commands name the engine as an argument ([`EngineState`], [`SheetState`]); Tauri resolves
//! it from the window that sent the call. Engines are created on first use and dropped with
//! their window.

use crate::sheet_cmds::SheetState;
use bo_engine::sheet::SheetEngine;
use bo_engine::{Engine, PendingSave, SystemFontIndex};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{Manager, Runtime};

/// The window created at start-up (`tauri.conf.json`).
pub(crate) const MAIN: &str = "main";

type Init<E> = Box<dyn FnOnce() -> Mutex<E> + Send>;
/// An engine, created when first locked.
pub(crate) type Cell<E> = Arc<LazyLock<Mutex<E>, Init<E>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The document / presentation engine of the calling window.
pub(crate) struct EngineState(pub(crate) Cell<Engine>);

impl<'de, R: Runtime> CommandArg<'de, R> for EngineState {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let view = command.message.webview_ref();
        let label = view.window_ref().label().to_owned();
        Ok(Self(view.state::<Engines>().doc(&label)))
    }
}

impl<'de, R: Runtime> CommandArg<'de, R> for SheetState {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let view = command.message.webview_ref();
        let label = view.window_ref().label().to_owned();
        Ok(Self(view.state::<Engines>().sheet(&label)))
    }
}

/// The engines of all windows, by window label.
#[derive(Default)]
pub(crate) struct Engines {
    docs: Mutex<HashMap<String, Cell<Engine>>>,
    sheets: Mutex<HashMap<String, Cell<SheetEngine>>>,
    /// Contents taken for a recovery copy and not written yet, by window label.
    taken: Mutex<HashMap<String, Vec<(u32, PendingSave)>>>,
    /// Installed fonts, once scanned; engines created later start with them.
    fonts: Arc<Mutex<Option<SystemFontIndex>>>,
}

impl Engines {
    pub(crate) fn doc(&self, window: &str) -> Cell<Engine> {
        let fonts = self.fonts.clone();
        lock(&self.docs)
            .entry(window.to_owned())
            .or_insert_with(|| {
                Arc::new(LazyLock::new(Box::new(move || {
                    let mut e = crate::perf::timed("engine_create", Engine::with_bundled_fonts);
                    e.set_utc_offset_minutes(crate::clock::utc_offset_minutes());
                    if let Some(f) = lock(&fonts).clone() {
                        e.set_system_fonts(f);
                    }
                    Mutex::new(e)
                })))
            })
            .clone()
    }

    pub(crate) fn sheet(&self, window: &str) -> Cell<SheetEngine> {
        let fonts = self.fonts.clone();
        lock(&self.sheets)
            .entry(window.to_owned())
            .or_insert_with(|| {
                Arc::new(LazyLock::new(Box::new(move || {
                    let mut e = SheetEngine::with_bundled_fonts();
                    e.set_recalc_on_open(true);
                    if let Some(f) = lock(&fonts).clone() {
                        e.set_system_fonts(f);
                    }
                    Mutex::new(e)
                })))
            })
            .clone()
    }

    /// Gives the installed fonts to the engines of the open windows and of later ones.
    pub(crate) fn set_system_fonts(&self, fonts: &SystemFontIndex) {
        *lock(&self.fonts) = Some(fonts.clone());
        let docs: Vec<_> = lock(&self.docs).values().cloned().collect();
        for e in docs {
            lock(&e).set_system_fonts(fonts.clone());
        }
        let sheets: Vec<_> = lock(&self.sheets).values().cloned().collect();
        for e in sheets {
            lock(&e).set_system_fonts(fonts.clone());
        }
    }

    /// The window is gone: its document is freed.
    pub(crate) fn remove(&self, window: &str) {
        lock(&self.docs).remove(window);
        lock(&self.sheets).remove(window);
        lock(&self.taken).remove(window);
    }

    /// Keeps what was taken of the file in `window`; the number is for [`Engines::claim`].
    pub(crate) fn keep_taken(&self, window: &str, copy: PendingSave) -> u32 {
        /// One being asked for by a timer, one because the session ends.
        const MOST: usize = 2;
        let mut all = lock(&self.taken);
        let list = all.entry(window.to_owned()).or_default();
        let id = list.last().map_or(1, |(id, _)| id.wrapping_add(1));
        if list.len() == MOST {
            list.remove(0);
        }
        list.push((id, copy));
        id
    }

    /// What was taken as `id`, once.
    pub(crate) fn claim(&self, window: &str, id: u32) -> Option<PendingSave> {
        let mut all = lock(&self.taken);
        let list = all.get_mut(window)?;
        let at = list.iter().position(|(i, _)| *i == id)?;
        Some(list.remove(at).1)
    }
}

/// Document windows, the one used last at the end: it receives the files the OS asks to open.
pub(crate) struct DocWindows(Mutex<Vec<String>>);

impl Default for DocWindows {
    fn default() -> Self {
        Self(Mutex::new(vec![MAIN.to_owned()]))
    }
}

impl DocWindows {
    pub(crate) fn add(&self, window: &str) {
        lock(&self.0).push(window.to_owned());
    }

    /// The window got the focus (audience and print windows are not in the list).
    pub(crate) fn focused(&self, window: &str) {
        let mut list = lock(&self.0);
        if let Some(at) = list.iter().position(|w| w == window) {
            let w = list.remove(at);
            list.push(w);
        }
    }

    pub(crate) fn remove(&self, window: &str) {
        lock(&self.0).retain(|w| w != window);
    }

    pub(crate) fn all(&self) -> Vec<String> {
        lock(&self.0).clone()
    }

    pub(crate) fn last_used(&self) -> Option<String> {
        lock(&self.0).last().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_edits_its_own_document() {
        let engines = Engines::default();
        lock(&engines.doc(MAIN)).new_document("first.docx").unwrap();
        lock(&engines.doc("doc-1"))
            .new_document("second.docx")
            .unwrap();
        lock(&engines.doc("doc-1"))
            .command_json(r#"{"cmd":"insertText","text":"only here"}"#)
            .ok();
        let first = lock(&engines.doc(MAIN)).save_docx().unwrap();
        engines.remove("doc-1");
        assert_eq!(first, lock(&engines.doc(MAIN)).save_docx().unwrap());
        // A window opened later under the same label starts without a document.
        assert!(lock(&engines.doc("doc-1")).save_docx().is_err());
    }

    #[test]
    fn what_was_taken_is_claimed_once_by_its_own_window() {
        let engines = Engines::default();
        let take = |text: &str| {
            let cell = engines.doc(MAIN);
            let mut e = lock(&cell);
            e.new_document("a.docx").unwrap();
            e.command_json(&format!(r#"{{"cmd":"insertText","text":"{text}"}}"#))
                .unwrap();
            let bytes = e.save_docx().unwrap();
            (
                engines.keep_taken(MAIN, e.save_docx_later().unwrap()),
                bytes,
            )
        };
        let (one, _) = take("one");
        let (two, bytes) = take("two");
        let (three, _) = take("three");
        assert!(engines.claim("doc-1", two).is_none());
        // Only the last two are kept.
        assert!(engines.claim(MAIN, one).is_none());
        // Another document is open since: the copy is that of its moment.
        assert_eq!(engines.claim(MAIN, two).unwrap().write().unwrap(), bytes);
        assert!(engines.claim(MAIN, two).is_none());
        engines.remove(MAIN);
        assert!(engines.claim(MAIN, three).is_none());
    }

    #[test]
    fn every_window_edits_its_own_workbook() {
        let engines = Engines::default();
        for (window, value) in [(MAIN, "one"), ("doc-1", "two")] {
            let cell = engines.sheet(window);
            let mut e = lock(&cell);
            e.new_workbook("book.xlsx").unwrap();
            e.set_inputs(0, &[(0, 0, value.to_owned())]).unwrap();
        }
        let shown = |window: &str| {
            serde_json::to_string(&lock(&engines.sheet(window)).cell(0, 0, 0).unwrap()).unwrap()
        };
        assert!(shown(MAIN).contains("one"));
        assert!(shown("doc-1").contains("two"));
    }

    #[test]
    fn files_go_to_the_window_used_last() {
        let windows = DocWindows::default();
        windows.add("doc-1");
        assert_eq!(windows.last_used().as_deref(), Some("doc-1"));
        windows.focused(MAIN);
        windows.focused("print-1");
        assert_eq!(windows.last_used().as_deref(), Some(MAIN));
        windows.remove(MAIN);
        assert_eq!(windows.last_used().as_deref(), Some("doc-1"));
        windows.remove("doc-1");
        assert_eq!(windows.last_used(), None);
    }
}
