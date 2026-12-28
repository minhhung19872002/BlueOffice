//! BlueOffice desktop shell (Tauri 2).
//!
//! The editor UI is the same React code as the web app; only the platform layer
//! differs. The engine runs natively here (`bo-engine`) and is exposed through
//! the commands below, mirroring the WASM API (`EngineHost`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]
// Tauri command handlers must take their arguments by value.
#![allow(clippy::needless_pass_by_value)]

mod automation;
mod chrome_cmds;
mod clip_cmds;
mod clock;
mod collab_cmds;
mod files;
mod gpu_cmds;
mod leave;
mod oidc_cmds;
mod perf;
mod print;
mod printer_cmds;
mod query_cmds;
mod sheet_cmds;
mod shell;
mod side_save;
mod sign_cmds;
mod slide_cmds;
mod update;
mod waiting;
mod windows;

use bo_engine::{DocInfo, SystemFontIndex};
use bo_savefile::Written;
use files::KnownFiles;
use print::PrintJobs;
use shell::{percent_decode, LaunchRequest};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::webview::PageLoadEvent;
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::DialogExt;
use windows::{DocWindows, EngineState, Engines};

#[cfg(feature = "heap-profile")]
#[global_allocator]
static PROFILE_ALLOCATOR: &stats_alloc::StatsAlloc<std::alloc::System> =
    &stats_alloc::INSTRUMENTED_SYSTEM;

/// Fonts compiled into the engine, in face-id order (same as the web manifest).
const FONT_FILES: &[&str] = &[
    "Tinos-Regular.ttf",
    "Tinos-Bold.ttf",
    "Tinos-Italic.ttf",
    "Tinos-BoldItalic.ttf",
    "LiberationSans-Regular.ttf",
    "LiberationSans-Bold.ttf",
    "LiberationSans-Italic.ttf",
    "LiberationSans-BoldItalic.ttf",
    "Carlito-Regular.ttf",
    "Carlito-Bold.ttf",
    "Carlito-Italic.ttf",
    "Carlito-BoldItalic.ttf",
    "Caladea-Regular.ttf",
    "Caladea-Bold.ttf",
    "Caladea-Italic.ttf",
    "Caladea-BoldItalic.ttf",
    "STIXTwoMath-Regular.ttf",
];

pub(crate) fn raw_body(req: &Request<'_>) -> Result<Vec<u8>, String> {
    match req.body() {
        InvokeBody::Raw(b) => Ok(b.clone()),
        InvokeBody::Json(_) => Err("expected a binary request body".into()),
    }
}

pub(crate) fn header_name(req: &Request<'_>) -> String {
    req.headers()
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map_or_else(|| "document".into(), percent_decode)
}

#[tauri::command]
fn engine_init(state: EngineState) -> usize {
    state.0.lock().map_or(0, |e| e.face_count())
}

#[tauri::command]
fn engine_open(
    state: EngineState,
    fonts: State<'_, FontsReady>,
    request: Request<'_>,
) -> Result<DocInfo, String> {
    // The first document waits (briefly) for the installed fonts.
    fonts.wait(FONT_WAIT);
    let bytes = raw_body(&request)?;
    let name = header_name(&request);
    // Password of a protected file ([MS-OFFCRYPTO]), percent-encoded.
    let password = request
        .headers()
        .get("x-password")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode);
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    perf::timed("engine_open", || {
        e.open_with_password(&bytes, &name, password.as_deref())
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_page(state: EngineState, index: usize) -> Result<String, String> {
    let e = state.0.lock().map_err(|e| e.to_string())?;
    perf::timed("engine_page", || e.page_json(index)).map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_glyph_outlines(
    state: EngineState,
    face: u32,
    glyphs: Vec<u16>,
) -> Result<String, String> {
    let e = state.0.lock().map_err(|e| e.to_string())?;
    Ok(perf::timed("engine_glyph_outlines", || {
        e.glyph_outlines_json(face, &glyphs)
    }))
}

#[tauri::command]
fn engine_export_pdf(state: EngineState) -> Result<Response, String> {
    let e = state.0.lock().map_err(|e| e.to_string())?;
    e.export_pdf().map(Response::new).map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_new(state: EngineState, name: String) -> Result<DocInfo, String> {
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    e.new_document(&name).map_err(|e| e.to_string())
}

/// Editing command (JSON `bo_engine::Command`) → `EditResult` JSON.
#[tauri::command]
fn engine_command(state: EngineState, json: String) -> Result<String, String> {
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    let measuring = perf::enabled();
    if measuring {
        e.set_layout_timing(true);
    }
    let result = perf::timed_of("engine_command", &json, || e.command_json(&json));
    if measuring {
        if let Some(elapsed) = e.take_layout_time() {
            perf::mark(
                "layout",
                Some(serde_json::json!({ "ms": elapsed.as_secs_f64() * 1000.0 })),
            );
        }
    }
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_insert_image(state: EngineState, request: Request<'_>) -> Result<String, String> {
    let bytes = raw_body(&request)?;
    let name = header_name(&request);
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    let r = e.insert_image(bytes, &name).map_err(|e| e.to_string())?;
    serde_json::to_string(&r).map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_media(state: EngineState, name: String) -> Result<Response, String> {
    let e = state.0.lock().map_err(|e| e.to_string())?;
    Ok(Response::new(
        e.media_resolved(&name)
            .map(std::borrow::Cow::into_owned)
            .unwrap_or_default(),
    ))
}

#[tauri::command]
fn engine_slide_notes(state: EngineState, index: usize) -> Result<String, String> {
    let e = state.0.lock().map_err(|e| e.to_string())?;
    e.slide_notes(index).map_err(|e| e.to_string())
}

/// The current state goes into a file now; the number is for `engine_mark_saved`.
#[tauri::command]
fn engine_begin_save(state: EngineState) -> Result<u32, String> {
    Ok(state.0.lock().map_err(|e| e.to_string())?.begin_save())
}

/// With `save`: the state of that `engine_begin_save` is stored, later edits stay unsaved.
#[tauri::command]
fn engine_mark_saved(state: EngineState, save: Option<u32>) -> Result<(), String> {
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    match save {
        Some(id) => e.finish_save(id),
        None => e.mark_saved(),
    }
    Ok(())
}

#[tauri::command]
fn bundled_fonts() -> Vec<&'static str> {
    FONT_FILES.to_vec()
}

#[derive(serde::Serialize)]
struct Picked {
    name: String,
    path: String,
}

#[tauri::command]
async fn pick_file(
    app: tauri::AppHandle,
    extensions: Vec<String>,
) -> Result<Option<Picked>, String> {
    let exts: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let picked = app
        .dialog()
        .file()
        .add_filter("Documents", &exts)
        .blocking_pick_file();
    let Some(fp) = picked else { return Ok(None) };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    Ok(Some(Picked {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.to_string_lossy().into_owned(),
    }))
}

#[tauri::command]
async fn read_file(
    window: tauri::WebviewWindow,
    known: State<'_, KnownFiles>,
    path: String,
) -> Result<Response, String> {
    // Noted first: a change while reading counts as made by somebody else.
    known.note(window.label(), std::path::Path::new(&path));
    std::fs::read(&path)
        .map(Response::new)
        .map_err(|e| format!("{path}: {e}"))
}

/// Save: writes over a file this window opened or saved (see `files.rs`).
#[tauri::command]
async fn replace_file(
    window: tauri::WebviewWindow,
    known: State<'_, KnownFiles>,
    request: Request<'_>,
) -> Result<files::Replaced, String> {
    let bytes = raw_body(&request)?;
    let path = request
        .headers()
        .get("x-file-path")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or("no path")?;
    Ok(known.replace(window.label(), std::path::Path::new(&path), &bytes))
}

#[tauri::command]
async fn save_file(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    known: State<'_, KnownFiles>,
    request: Request<'_>,
) -> Result<Option<String>, String> {
    let bytes = raw_body(&request)?;
    let name = header_name(&request);
    if let Some(path) = std::env::var(shell::E2E_SAVE_DIR_ENV)
        .ok()
        .and_then(|d| shell::e2e_save_path(&d, &name))
    {
        bo_savefile::write(&path, &bytes).map_err(|e| e.to_string())?;
        known.note(window.label(), &path);
        return Ok(Some(path.to_string_lossy().into_owned()));
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_owned())
        .unwrap_or_default();
    let mut dlg = app.dialog().file().set_file_name(&name);
    if !ext.is_empty() {
        dlg = dlg.add_filter(ext.to_uppercase(), &[ext.as_str()]);
    }
    let Some(fp) = dlg.blocking_save_file() else {
        return Ok(None);
    };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    if bo_savefile::write(&path, &bytes).map_err(|e| e.to_string())? == Written::InPlace {
        eprintln!("save: {} was written in place", path.display());
    }
    known.note(window.label(), &path);
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Prints the engine's PDF through the OS print UI (see `print.rs`). Returns the
/// label of the print window, or `None` when the PDF went to the default viewer.
#[tauri::command]
async fn print_pdf(
    app: tauri::AppHandle,
    jobs: State<'_, PrintJobs>,
    request: Request<'_>,
) -> Result<Option<String>, String> {
    let bytes = raw_body(&request)?;
    let name = header_name(&request);
    if print::strategy() == print::Strategy::Window {
        match open_print_window(&app, &jobs, bytes.clone(), &name) {
            Ok(label) => return Ok(Some(label)),
            // No print window (web view error): the default viewer still prints.
            Err(e) => eprintln!("print window: {e}"),
        }
    }
    let stem = print::temp_file_stem(&name);
    let path: PathBuf = std::env::temp_dir().join(format!("blueoffice-print-{stem}.pdf"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    open_with_system(&path)?;
    Ok(None)
}

/// Window showing the PDF (`boprint` protocol) whose web view print dialog opens once loaded.
fn open_print_window(
    app: &tauri::AppHandle,
    jobs: &PrintJobs,
    pdf: Vec<u8>,
    name: &str,
) -> Result<String, String> {
    let id = jobs.add(pdf)?;
    let label = print::window_label(id);
    let url: tauri::Url = match print::job_url(id, cfg!(windows)).parse() {
        Ok(u) => u,
        Err(e) => {
            jobs.remove(id);
            return Err(format!("{e}"));
        }
    };
    // Windows serves custom schemes on `http://<scheme>.localhost`.
    let target = if cfg!(windows) {
        WebviewUrl::External(url)
    } else {
        WebviewUrl::CustomProtocol(url)
    };
    let dialog = print::dialog_enabled(std::env::var(print::DIALOG_ENV).ok().as_deref());
    let started = Arc::new(AtomicBool::new(false));
    let built = automation::apply(WebviewWindowBuilder::new(app, &label, target))
        .title(print::window_title(name))
        .inner_size(900.0, 1000.0)
        .on_page_load(move |w, payload| {
            if dialog
                && payload.event() == PageLoadEvent::Finished
                && !started.swap(true, Ordering::SeqCst)
            {
                // The PDF viewer initialises after the load event.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1200));
                    if let Err(e) = w.print() {
                        eprintln!("print dialog: {e}");
                    }
                });
            }
        })
        .build();
    match built {
        Ok(w) => {
            let handle = app.clone();
            w.on_window_event(move |e| {
                if matches!(e, WindowEvent::Destroyed) {
                    handle.state::<PrintJobs>().remove(id);
                }
            });
            Ok(label)
        }
        Err(e) => {
            jobs.remove(id);
            Err(e.to_string())
        }
    }
}

/// `boprint://localhost/<job>.pdf`: the PDF of an open print window.
fn serve_print_job(app: &tauri::AppHandle, path: &str) -> tauri::http::Response<Vec<u8>> {
    let pdf = print::job_of_path(path).and_then(|id| app.state::<PrintJobs>().get(id));
    let builder = tauri::http::Response::builder().header("Cache-Control", "no-store");
    match pdf {
        Some(pdf) => builder.header("Content-Type", "application/pdf").body(pdf),
        None => builder.status(404).body(Vec::new()),
    }
    .unwrap_or_default()
}

/// "Check for updates" (`update.rs`).
#[cfg(feature = "updater")]
#[tauri::command]
async fn update_check(app: tauri::AppHandle) -> update::UpdateStatus {
    let current = app.package_info().version.to_string();
    match updater_for(&app) {
        Ok(None) => update::UpdateStatus::NotConfigured,
        Ok(Some(u)) => match u.check().await {
            Ok(found) => update::status_of(
                &current,
                found.map(|r| (r.version, r.body, r.date.map(|d| d.to_string()))),
            ),
            Err(e) => update::UpdateStatus::Failed {
                message: e.to_string(),
            },
        },
        Err(message) => update::UpdateStatus::Failed { message },
    }
}

#[cfg(not(feature = "updater"))]
#[tauri::command]
fn update_check() -> update::UpdateStatus {
    update::UpdateStatus::Disabled
}

/// Downloads and verifies (minisign signature) the update, asks every window about unsaved
/// changes, then installs it and restarts. `false`: a window stays, nothing was installed.
#[cfg(feature = "updater")]
#[tauri::command]
async fn update_install(app: tauri::AppHandle) -> Result<bool, String> {
    let u = updater_for(&app)?.ok_or("updates are not configured")?;
    let Some(found) = u.check().await.map_err(|e| e.to_string())? else {
        return Err("no update available".into());
    };
    let bytes = found
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    if !leave::all_may_leave(app.clone()).await {
        return Ok(false);
    }
    // On Windows the installer ends this process itself.
    if let Err(e) = found.install(bytes) {
        leave::stay(&app);
        return Err(e.to_string());
    }
    app.restart()
}

#[cfg(not(feature = "updater"))]
#[tauri::command]
fn update_install() -> Result<bool, String> {
    Err("updates are disabled in this build".into())
}

/// The question of [`update_install`] alone, for the desktop E2E (never in shipped builds).
#[tauri::command]
async fn automation_all_may_leave(app: tauri::AppHandle) -> Result<bool, String> {
    if cfg!(feature = "webdriver") {
        Ok(leave::all_may_leave(app).await)
    } else {
        Err("webdriver builds only".into())
    }
}

/// The updater for the configured (or `BLUEOFFICE_UPDATE_URL`) endpoints; `None` if not configured.
#[cfg(feature = "updater")]
fn updater_for(app: &tauri::AppHandle) -> Result<Option<tauri_plugin_updater::Updater>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let plugins = serde_json::to_value(&app.config().plugins).unwrap_or_default();
    let (key, configured) = update::plugin_config(&plugins);
    let env = update::env_endpoints(std::env::var(update::URL_ENV).ok().as_deref())?;
    if !update::configured(&key, configured, env.len()) {
        return Ok(None);
    }
    let mut b = app.updater_builder();
    if !env.is_empty() {
        let urls = env
            .iter()
            .map(|u| u.parse::<tauri::Url>().map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        b = b.endpoints(urls).map_err(|e| e.to_string())?;
    }
    b.build().map(Some).map_err(|e| e.to_string())
}

/// The folder of the font list; automation keeps out of the user's, as in [`cache_path`].
fn font_list_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    #[cfg(feature = "webdriver")]
    if let Some(dir) = std::env::var_os("BLUEOFFICE_E2E_CACHE_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    app.path().app_cache_dir().ok()
}

/// Installed OS fonts for documents (off with `BLUEOFFICE_SYSTEM_FONTS=0`); the
/// index is cached in the app cache folder (`system-fonts.txt`).
fn system_fonts(app: &tauri::AppHandle) -> Option<SystemFontIndex> {
    if !shell::system_fonts_enabled(std::env::var(shell::SYSTEM_FONTS_ENV).ok().as_deref()) {
        return None;
    }
    let cache = font_list_dir(app).map(|d| d.join("system-fonts.txt"));
    Some(SystemFontIndex::scan_cached(
        &SystemFontIndex::default_dirs(),
        cache.as_deref(),
    ))
}

/// Longest wait of a document open for the font scan.
pub(crate) const FONT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Set once the installed fonts are indexed (scanned off the main thread at startup).
#[derive(Default)]
pub(crate) struct FontsReady(Mutex<bool>, std::sync::Condvar);

impl FontsReady {
    fn done(&self) {
        if let Ok(mut d) = self.0.lock() {
            *d = true;
        }
        self.1.notify_all();
    }

    pub(crate) fn wait(&self, max: std::time::Duration) {
        if let Ok(g) = self.0.lock() {
            let _ = self.1.wait_timeout_while(g, max, |d| !*d);
        }
    }
}

fn open_with_system(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd")
        .args(["/C", "start", ""])
        .arg(path)
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(path).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// File passed on the command line (file association: `bluedoc.exe file.docx`).
#[tauri::command]
fn startup_file() -> Option<String> {
    shell::classify_args(std::env::args().skip(1))
        .into_iter()
        .find_map(|r| match r {
            LaunchRequest::File { path } => Some(path),
            LaunchRequest::Link(_) | LaunchRequest::Auth { .. } => None,
        })
}

/// Deep link passed on the command line (`bluedoc://open?host=…&file=…`).
#[tauri::command]
fn startup_link() -> Option<shell::DeepLink> {
    shell::classify_args(std::env::args().skip(1))
        .into_iter()
        .find_map(|r| match r {
            LaunchRequest::Link(l) => Some(l),
            LaunchRequest::File { .. } | LaunchRequest::Auth { .. } => None,
        })
}

/// BlueOffice server for host files (`BLUEOFFICE_SERVER`), if configured.
#[tauri::command]
fn server_url() -> Option<String> {
    std::env::var(shell::SERVER_ENV)
        .ok()
        .and_then(|v| shell::normalize_server_url(&v))
}

/// Whether the process was started for a file or a deep link (else the Start screen shows).
#[tauri::command]
fn has_launch_request() -> bool {
    shell::classify_args(std::env::args().skip(1))
        .iter()
        .any(|r| !matches!(r, LaunchRequest::Auth { .. }))
}

/// Opens a web page (host sign-in) in the system browser.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let url = shell::external_url(&url)?;
    // No shell in between: the URL is a single argument (`&` stays literal).
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// Offline cache folder of the desktop platform (`OfflineCache`, prompt §3.4):
/// `<app local data>/offline/<hex key>.bin`. Holds offline saves of host files,
/// so it is not the OS cache directory (which may be cleaned).
fn cache_path(app: &tauri::AppHandle, key: &str) -> Result<PathBuf, String> {
    // Automation must never overwrite the user's recovery or offline files. This override
    // exists only in the webdriver build and points to a per-run temporary directory.
    #[cfg(feature = "webdriver")]
    if let Some(dir) = std::env::var_os("BLUEOFFICE_E2E_CACHE_DIR").filter(|v| !v.is_empty()) {
        perf::mark("cache-isolated", None);
        return Ok(PathBuf::from(dir).join(shell::cache_file_name(key)?));
    }
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("offline");
    Ok(dir.join(shell::cache_file_name(key)?))
}

/// Whether the dedicated WebDriver build has a separate test cache configured.
#[tauri::command]
fn automation_cache_isolated() -> bool {
    cfg!(feature = "webdriver")
        && std::env::var_os("BLUEOFFICE_E2E_CACHE_DIR").is_some_and(|v| !v.is_empty())
}

/// Rust allocator counters for diagnostic WebDriver builds only.
#[tauri::command]
fn automation_heap_stats() -> serde_json::Value {
    #[cfg(feature = "heap-profile")]
    {
        let stats = PROFILE_ALLOCATOR.stats();
        serde_json::json!({
            "allocated": stats.bytes_allocated,
            "deallocated": stats.bytes_deallocated,
            "inUse": stats.bytes_allocated.saturating_sub(stats.bytes_deallocated),
        })
    }
    #[cfg(not(feature = "heap-profile"))]
    serde_json::Value::Null
}

#[tauri::command]
async fn cache_get(app: tauri::AppHandle, key: String) -> Result<Response, String> {
    match std::fs::read(cache_path(&app, &key)?) {
        Ok(b) => Ok(Response::new(b)),
        // The web view maps this rejection to `null`.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(CACHE_MISSING.into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Error string of a missing cache entry.
const CACHE_MISSING: &str = "cache:missing";

#[tauri::command]
async fn cache_put(app: tauri::AppHandle, request: Request<'_>) -> Result<(), String> {
    let key = request
        .headers()
        .get("x-cache-key")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or("missing x-cache-key")?;
    store(&cache_path(&app, &key)?, &raw_body(&request)?)
}

/// Flushed, then put in place: neither a crash nor a power cut leaves a half-written save.
fn store(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    stored(bo_savefile::write(path, bytes))
}

/// The answer of `cache_put` and `copy_store` when there is no room.
const DISK_FULL: &str = "disk:full";

fn stored(written: std::io::Result<bo_savefile::Written>) -> Result<(), String> {
    use std::io::ErrorKind::{QuotaExceeded, StorageFull};
    match written {
        Ok(_) => Ok(()),
        Err(e) if matches!(e.kind(), StorageFull | QuotaExceeded) => Err(DISK_FULL.into()),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
async fn cache_delete(app: tauri::AppHandle, key: String) -> Result<(), String> {
    match std::fs::remove_file(cache_path(&app, &key)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Opens another native document window (`query` e.g. `app=sheet`).
#[tauri::command]
async fn open_window(app: tauri::AppHandle, query: String) -> Result<String, String> {
    let url = shell::window_url(&query)?;
    let label = shell::next_window_label();
    let title = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "BlueOffice".into());
    automation::apply(WebviewWindowBuilder::new(
        &app,
        &label,
        WebviewUrl::App(url.into()),
    ))
    .title(title)
    .inner_size(1280.0, 860.0)
    .min_inner_size(720.0, 480.0)
    // Same chrome as the main window (tauri.conf.json, ADR-0016): the web title bar is the
    // caption on Windows; macOS / Linux keep their native frame.
    .decorations(!cfg!(windows))
    .transparent(cfg!(windows))
    .build()
    .map_err(|e| e.to_string())?;
    app.state::<DocWindows>().add(&label);
    Ok(label)
}

/// A monitor the audience screen of a slide show can go to (logical pixels).
#[derive(serde::Serialize)]
struct DisplayOut {
    id: String,
    label: String,
    primary: bool,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// Logical position and size of a monitor.
fn monitor_box(m: &tauri::Monitor) -> (f64, f64, f64, f64) {
    let s = m.scale_factor();
    let (p, z) = (m.position(), m.size());
    (
        f64::from(p.x) / s,
        f64::from(p.y) / s,
        f64::from(z.width) / s,
        f64::from(z.height) / s,
    )
}

/// Monitors of the system, for the slide show's audience screen.
#[tauri::command]
fn list_displays(app: tauri::AppHandle) -> Result<Vec<DisplayOut>, String> {
    let primary = app.primary_monitor().map_err(|e| e.to_string())?;
    let list = app.available_monitors().map_err(|e| e.to_string())?;
    Ok(list
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let (left, top, width, height) = monitor_box(m);
            DisplayOut {
                id: i.to_string(),
                label: m.name().cloned().unwrap_or_default(),
                primary: primary
                    .as_ref()
                    .is_some_and(|p| p.position() == m.position() && p.size() == m.size()),
                left,
                top,
                width,
                height,
            }
        })
        .collect())
}

/// Opens a window (`query` e.g. `app=slide&audience=…`) full screen on monitor
/// `display` (index into `list_displays`), or as a normal window without one.
#[tauri::command]
async fn open_window_on(
    app: tauri::AppHandle,
    query: String,
    display: Option<usize>,
) -> Result<String, String> {
    let url = shell::window_url(&query)?;
    let label = shell::next_window_label();
    let title = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "BlueOffice".into());
    let monitor = display.and_then(|i| app.available_monitors().ok()?.into_iter().nth(i));
    let mut b = automation::apply(WebviewWindowBuilder::new(
        &app,
        &label,
        WebviewUrl::App(url.into()),
    ))
    .title(title);
    b = match monitor {
        Some(m) => {
            let (x, y, w, h) = monitor_box(&m);
            b.position(x, y).inner_size(w, h).fullscreen(true)
        }
        None => b.inner_size(1280.0, 860.0).min_inner_size(720.0, 480.0),
    };
    b.build().map_err(|e| e.to_string())?;
    Ok(label)
}

/// Forwards OS open requests (second instance, deep link) to the document window used last;
/// only that window opens the file.
fn dispatch_requests(app: &tauri::AppHandle, requests: Vec<LaunchRequest>) {
    let target = app
        .state::<DocWindows>()
        .last_used()
        .unwrap_or_else(|| windows::MAIN.into());
    if let Some(w) = app.get_webview_window(&target) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    for r in requests {
        let _ = match r {
            LaunchRequest::File { path } => app.emit_to(target.as_str(), "open-file", path),
            LaunchRequest::Link(link) => app.emit_to(target.as_str(), "open-link", link),
            LaunchRequest::Auth { url } => app.emit("auth-callback", url),
        };
    }
}

/// How many document windows are open (File › Close: the last one stays).
#[tauri::command]
fn document_windows(windows: State<'_, DocWindows>) -> usize {
    windows.all().len()
}

/// View › Arrange All: tiles the visible document windows over the monitor of the calling
/// window (a strip is left for the task bar); `cascade`: one over the other, a step apart
/// (View › Cascade). Returns how many windows were placed.
#[tauri::command]
fn arrange_windows(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    cascade: Option<bool>,
) -> Result<usize, String> {
    /// Height kept free for the task bar / dock (logical pixels).
    const BAR: f64 = 48.0;
    let monitor = window
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no monitor".to_owned())?;
    let (x, y, w, h) = monitor_box(&monitor);
    let mut wins: Vec<(String, tauri::WebviewWindow)> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, w)| shell::is_document_window(label) && w.is_visible().unwrap_or(false))
        .collect();
    wins.sort_by(|a, b| a.0.cmp(&b.0));
    let area = (x, y, w, (h - BAR).max(240.0));
    let cascade = cascade.unwrap_or(false);
    let rects = if cascade {
        // The calling window last: on top.
        wins.sort_by_key(|(label, _)| label == window.label());
        shell::cascade_windows(wins.len(), area)
    } else {
        shell::tile_windows(wins.len(), area)
    };
    for ((_, win), (left, top, width, height)) in wins.iter().zip(rects) {
        let _ = win.unminimize();
        let _ = win.unmaximize();
        win.set_position(tauri::LogicalPosition::new(left, top))
            .map_err(|e| e.to_string())?;
        win.set_size(tauri::LogicalSize::new(width, height))
            .map_err(|e| e.to_string())?;
        if cascade {
            let _ = win.set_focus();
        }
    }
    Ok(wins.len())
}

/// View › Hide / Unhide: hides the calling window, or shows it in front.
#[tauri::command]
fn set_window_visible(window: tauri::WebviewWindow, visible: bool) -> Result<(), String> {
    if visible {
        window.show().and_then(|()| window.set_focus())
    } else {
        window.hide()
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_title(window: tauri::WebviewWindow, title: String) -> Result<(), String> {
    window.set_title(&title).map_err(|e| e.to_string())
}

fn main() {
    perf::mark("process-main", None);
    chrome_cmds::follow_region();
    let builder = tauri::Builder::default();
    // Must be the first plugin: a second launch forwards its args here. A measured run
    // (BLUEOFFICE_PERF_LOG) is its own instance, so a copy already open elsewhere on the
    // machine does not take its launch.
    let builder = if perf::enabled() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            dispatch_requests(app, shell::classify_args(argv.iter().skip(1)));
        }))
    };
    let builder = builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol(print::SCHEME, |ctx, req| {
            serve_print_job(ctx.app_handle(), req.uri().path())
        });
    #[cfg(feature = "updater")]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    // Start-up / latency probe of the web views (BLUEOFFICE_PERF_LOG only).
    let builder = match perf::plugin() {
        Some(p) => builder.plugin(p),
        None => builder,
    };
    builder
        .on_window_event(|w, event| match event {
            WindowEvent::Focused(true) => w.state::<DocWindows>().focused(w.label()),
            WindowEvent::Destroyed => {
                w.state::<DocWindows>().remove(w.label());
                w.state::<Engines>().remove(w.label());
                w.state::<leave::LeaveRequests>().closed(w.label());
                w.state::<KnownFiles>().remove_window(w.label());
            }
            _ => {}
        })
        .on_page_load(|w, payload| {
            let event = match payload.event() {
                PageLoadEvent::Started => "page-load-started",
                PageLoadEvent::Finished => "page-load-finished",
            };
            perf::mark(event, Some(serde_json::json!({ "window": w.label() })));
        })
        .setup(|app| {
            perf::mark("setup", None);
            app.manage(Engines::default());
            app.manage(DocWindows::default());
            app.manage(leave::LeaveRequests::default());
            app.manage(KnownFiles::default());
            app.manage(PrintJobs::default());
            app.manage(printer_cmds::PrinterSettings::default());
            app.manage(FontsReady::default());
            // Temporary files of saves a crash broke off.
            if let Ok(any) = cache_path(app.handle(), "any") {
                std::thread::spawn(move || any.parent().map(bo_savefile::clean));
            }
            #[cfg(feature = "webdriver")]
            automation::create_main(app)?;
            // The configs turn the system frame off for the Windows caption (ADR-0016); the
            // other desktops keep their native frame.
            #[cfg(not(windows))]
            for w in app.webview_windows().values() {
                let _ = w.set_decorations(true);
            }
            // Index the installed fonts without delaying the window.
            let fonts_app = app.handle().clone();
            std::thread::spawn(move || {
                // Construct the engine off the window setup path, even when system fonts are
                // disabled. LazyLock also makes a simultaneous first command wait safely.
                let engines = fonts_app.state::<Engines>();
                LazyLock::force(&engines.doc(windows::MAIN));
                if let Some(fonts) = system_fonts(&fonts_app) {
                    engines.set_system_fonts(&fonts);
                }
                fonts_app.state::<FontsReady>().done();
                perf::mark("system-fonts-ready", None);
            });
            // Windows/Linux dev builds: register schemes at runtime (installers do it at install time).
            #[cfg(all(debug_assertions, any(windows, target_os = "linux")))]
            let _ = app.deep_link().register_all();
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                let reqs = event
                    .urls()
                    .iter()
                    .filter_map(|u| {
                        shell::parse_auth_callback(u.as_str())
                            .map(|url| LaunchRequest::Auth { url })
                            .or_else(|| {
                                shell::parse_deep_link(u.as_str())
                                    .ok()
                                    .map(LaunchRequest::Link)
                            })
                    })
                    .collect();
                dispatch_requests(&handle, reqs);
            });
            perf::mark("setup-done", None);
            Ok(())
        })
        .invoke_handler(side_save::around::<tauri::Wry>(tauri::generate_handler![
            chrome_cmds::chrome_info,
            chrome_cmds::input_language,
            oidc_cmds::oidc_loopback_start,
            oidc_cmds::oidc_http,
            chrome_cmds::chrome_set_backdrop,
            chrome_cmds::chrome_set_max_button,
            chrome_cmds::chrome_system_menu,
            chrome_cmds::session_hold,
            clip_cmds::clipboard_write,
            clip_cmds::clipboard_read,
            automation_cache_isolated,
            automation_heap_stats,
            engine_init,
            engine_open,
            engine_page,
            gpu_cmds::engine_gpu_available,
            gpu_cmds::engine_gpu_page,
            engine_glyph_outlines,
            engine_export_pdf,
            engine_new,
            engine_command,
            engine_insert_image,
            engine_media,
            engine_slide_notes,
            engine_begin_save,
            engine_mark_saved,
            slide_cmds::engine_slide_command,
            slide_cmds::engine_slide_insert_picture,
            slide_cmds::engine_video_begin,
            slide_cmds::engine_video_frame,
            slide_cmds::engine_video_gif_add,
            slide_cmds::engine_video_gif_finish,
            slide_cmds::engine_video_end,
            slide_cmds::engine_slide_export,
            slide_cmds::engine_print_pdf,
            slide_cmds::engine_print_preview,
            collab_cmds::engine_collab_start,
            collab_cmds::engine_collab_apply,
            collab_cmds::engine_collab_peers,
            collab_cmds::engine_collab_stop,
            collab_cmds::engine_slide_collab_start,
            collab_cmds::engine_slide_collab_apply,
            collab_cmds::engine_slide_collab_peers,
            bundled_fonts,
            pick_file,
            query_cmds::pick_folder,
            query_cmds::read_folder,
            query_cmds::fetch_web,
            read_file,
            save_file,
            replace_file,
            print_pdf,
            printer_cmds::printers,
            printer_cmds::printer_properties,
            printer_cmds::engine_print_to,
            printer_cmds::sheet_print_to,
            printer_cmds::reveal_file,
            printer_cmds::file_times,
            printer_cmds::list_folder,
            startup_file,
            startup_link,
            server_url,
            has_launch_request,
            open_url,
            cache_get,
            cache_put,
            side_save::copy_store,
            side_save::copy_forget,
            cache_delete,
            open_window,
            list_displays,
            open_window_on,
            arrange_windows,
            document_windows,
            set_window_visible,
            update_check,
            update_install,
            leave::leave_answer,
            automation_all_may_leave,
            sheet_cmds::sheet_open,
            sheet_cmds::sheet_call,
            sheet_cmds::sheet_binary,
            sign_cmds::sign_document,
            sign_cmds::verify_document,
            sign_cmds::sign_defaults,
            sign_cmds::sign_token_certificates,
            set_title,
            perf::perf_mark
        ]))
        .run({
            let context = tauri::generate_context!();
            perf::mark("context-ready", None);
            context
        })
        .expect("error while running BlueOffice");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_list_matches_web_manifest() {
        let manifest = include_str!("../../../../assets/fonts/manifest.json");
        let v: serde_json::Value = serde_json::from_str(manifest).unwrap();
        let fonts: Vec<&str> = v["fonts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        assert_eq!(fonts, FONT_FILES);
    }
}
