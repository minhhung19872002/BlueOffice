//! Bytes for a save or a recovery copy without stopping the window.
//!
//! What is saved is taken here, on the window's thread and in the order of the messages, so
//! that a file opened right after can never get into it. Only the writing, which takes seconds
//! for a big file, goes to another thread.

use bo_engine::PendingSave;
use tauri::ipc::{Invoke, InvokeBody, InvokeError, InvokeMessage, Response};
use tauri::{Manager, Runtime};

use crate::windows::Engines;

/// The commands of `next` and, before them, the three that save.
pub(crate) fn around<R: Runtime>(
    next: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let Some(taken) = take(&invoke.message) else {
            return next(invoke);
        };
        match taken {
            Err(e) => invoke.resolver.reject(e),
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
    let slides = command == "engine_save_pptx";
    let workbook = command == "sheet_binary" && is_xlsx_save(message.payload());
    if !(slides || workbook || command == "engine_save_docx") {
        return None;
    }
    let view = message.webview_ref();
    let label = view.window_ref().label().to_owned();
    let engines = view.state::<Engines>();
    if workbook {
        let cell = engines.sheet(&label);
        let taken = match cell.lock() {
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
}
