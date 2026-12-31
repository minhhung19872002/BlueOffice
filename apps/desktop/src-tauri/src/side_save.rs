//! Bytes for a save or a recovery copy without stopping the window.
//!
//! What is saved is taken here, on the window's thread and in the order of the messages, so
//! that a file opened right after can never get into it. Only the writing, which takes seconds
//! for a big file, goes to another thread.

use bo_engine::PendingSave;
use tauri::ipc::{Invoke, InvokeBody, InvokeError, InvokeMessage, Response};
use tauri::{Manager, Runtime};

use crate::windows::Engines;

/// Takes the open file for a recovery copy.
const COPY_TAKE: &str = "copy_take";

/// The answer to `copy_store` when what was taken is not there any more.
const COPY_GONE: &str = "copy:gone";

/// Writes the recovery copy taken as `id` (`copy_take`) under the cache key `key`. The bytes
/// stay out of the web view, which stands still while it is handed those of a big file.
#[tauri::command]
pub(crate) async fn copy_store(
    window: tauri::WebviewWindow,
    engines: tauri::State<'_, Engines>,
    id: u32,
    key: String,
) -> Result<(), String> {
    let copy = engines.claim(window.label(), id).ok_or(COPY_GONE)?;
    let path = crate::cache_path(window.app_handle(), &key)?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = copy.write().map_err(|e| e.to_string())?;
        crate::store(&path, &bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The copy taken as `id` is not wanted.
#[tauri::command]
pub(crate) fn copy_forget(
    window: tauri::WebviewWindow,
    engines: tauri::State<'_, Engines>,
    id: u32,
) {
    drop(engines.claim(window.label(), id));
}

/// The commands of `next` and, before them, those that take the open file: the three that save
/// and `copy_take`.
pub(crate) fn around<R: Runtime>(
    next: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let Some(taken) = take(&invoke.message) else {
            return next(invoke);
        };
        match taken {
            Err(e) => invoke.resolver.reject(e),
            Ok(later) if invoke.message.command() == COPY_TAKE => {
                let view = invoke.message.webview_ref();
                let label = view.window_ref().label().to_owned();
                let id = view.state::<Engines>().keep_taken(&label, later);
                invoke.resolver.resolve(id);
            }
            Ok(later) => invoke.resolver.respond_async(async move {
                tauri::async_runtime::spawn_blocking(move || later.write())
                    .await
                    .map_err(|e| InvokeError::from(e.to_string()))?
                    .map(Response::new)
                    .map_err(|e| InvokeError::from(e.to_string()))
            }),
        }
        true
    }
}

/// `None`: another command.
fn take<R: Runtime>(message: &InvokeMessage<R>) -> Option<Result<PendingSave, String>> {
    let command = message.command();
    let (slides, workbook) = match (command, message.payload()) {
        ("engine_save_docx", _) => (false, false),
        ("engine_save_pptx", _) => (true, false),
        ("sheet_binary", body) if is_xlsx_save(body) => (false, true),
        (COPY_TAKE, InvokeBody::Json(v)) => match v["kind"].as_str() {
            Some("docx") => (false, false),
            Some("pptx") => (true, false),
            Some("xlsx") => (false, true),
            _ => return Some(Err("copy_take: unknown kind".into())),
        },
        _ => return None,
    };
    let view = message.webview_ref();
    let label = view.window_ref().label().to_owned();
    let engines = view.state::<Engines>();
    if workbook {
        let cell = engines.sheet(&label);
        let taken = match cell.lock() {
            // A copy put aside is one for recovery.
            Ok(mut e) if command == COPY_TAKE => e.save_recovery_later().map_err(|e| e.to_string()),
            Ok(mut e) => e.save_later().map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        return Some(taken);
    }
    let cell = engines.doc(&label);
    let taken = match cell.lock() {
        Ok(e) if slides => e.save_pptx_later().map_err(|e| e.to_string()),
        Ok(e) => e.save_docx_later().map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    Some(taken)
}

fn is_xlsx_save(body: &InvokeBody) -> bool {
    let InvokeBody::Json(v) = body else {
        return false;
    };
    v["method"] == "save" && v["args"][0] == "xlsx"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_workbook_file_is_taken_from_the_binary_command() {
        let body = InvokeBody::Json;
        assert!(is_xlsx_save(&body(
            json!({ "method": "save", "args": ["xlsx", 0] })
        )));
        for other in [
            json!({ "method": "save", "args": ["csv", 0] }),
            json!({ "method": "exportPdf", "args": [] }),
            json!({ "method": "save" }),
            json!(null),
        ] {
            assert!(!is_xlsx_save(&body(other)));
        }
        assert!(!is_xlsx_save(&InvokeBody::Raw(vec![])));
    }

    /// A disk with room for `room` bytes more: what is written beyond that fails as there.
    fn store_with_room(path: &std::path::Path, bytes: &[u8], room: usize) -> Result<(), String> {
        let len = u64::try_from(bytes.len()).expect("length");
        crate::stored(bo_savefile::write_from(path, len, &mut |f| {
            f.write_all(&bytes[..bytes.len().min(room)])?;
            if bytes.len() > room {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            Ok(())
        }))
    }

    /// The good copy stays whole while there is no room, and the next one goes over it.
    #[test]
    fn a_full_disk_keeps_the_last_good_copy() {
        let dir = std::env::temp_dir().join(format!("bo-copy-full-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let path = dir.join("copy.bin");
        let typed = r#"{"cmd":"insertText","text":"more and more"}"#;
        let mut e = bo_engine::Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("new");
        let good = e.save_docx_later().and_then(PendingSave::write);
        let good = good.expect("written");
        store_with_room(&path, &good, usize::MAX).expect("stored");
        for room in [0, 1, good.len() / 2] {
            e.command_json(typed).expect("the document can be changed");
            let next = e.save_docx_later().and_then(PendingSave::write);
            let next = next.expect("written");
            let full = store_with_room(&path, &next, room);
            assert_eq!(full, Err(crate::DISK_FULL.to_owned()));
            assert_eq!(std::fs::read(&path).expect("copy"), good, "{room}");
            // Nothing half is left that would take the last room.
            assert_eq!(std::fs::read_dir(&dir).expect("list").count(), 1);
        }
        let last = e.save_docx_later().and_then(PendingSave::write);
        let last = last.expect("written");
        store_with_room(&path, &last, usize::MAX).expect("there is room again");
        assert_eq!(std::fs::read(&path).expect("copy"), last);
        std::fs::remove_dir_all(&dir).expect("removed");
    }
}
