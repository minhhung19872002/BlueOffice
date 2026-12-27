//! The Print page of the desktop apps: the printers of this computer, their own settings and a
//! job sent straight to one of them (`bo_winchrome::printer`). Elsewhere no printer is listed
//! and the page prints through the system's print window (`print.rs`).

use crate::sheet_cmds::SheetState;
use crate::windows::EngineState;
use serde::{Deserialize, Serialize};
use tauri::State;

/// A printer the page can choose.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PrinterInfo {
    name: String,
    default: bool,
    offline: bool,
    both_sides: bool,
}

/// Sides of the paper a job uses.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Sides {
    #[default]
    One,
    LongEdge,
    ShortEdge,
}

/// Where a job goes.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Target {
    printer: String,
    title: String,
    /// Absent: as the printer is set.
    sides: Option<Sides>,
}

/// Settings chosen in the printers' own dialogs, by printer, until the app ends.
#[derive(Default)]
pub(crate) struct PrinterSettings(
    #[cfg(windows)]
    std::sync::Mutex<std::collections::HashMap<String, bo_winchrome::printer::Settings>>,
);

/// Every printer of this computer (none where the page cannot print on one itself).
#[tauri::command(async)]
pub(crate) fn printers() -> Vec<PrinterInfo> {
    #[cfg(windows)]
    {
        bo_winchrome::printer::printers()
            .into_iter()
            .map(|p| PrinterInfo {
                name: p.name,
                default: p.default,
                offline: p.offline,
                both_sides: p.both_sides,
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Shows the printer's own settings; whether they were changed.
#[tauri::command(async)]
#[cfg_attr(not(windows), allow(unused_variables, clippy::needless_pass_by_value))]
pub(crate) fn printer_properties(
    window: tauri::WebviewWindow,
    settings: State<'_, PrinterSettings>,
    printer: String,
) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let base = settings
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .get(&printer)
            .cloned();
        let Some(chosen) = bo_winchrome::printer::properties(owner, &printer, base.as_ref()) else {
            return Ok(false);
        };
        settings
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(printer, chosen);
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        Err("no printer settings on this system".into())
    }
}

/// Gives sheet `usize` at `f32` pixels per point: width, height, RGBA.
type Draw<'a> = &'a mut dyn FnMut(usize, f32) -> Result<(u32, u32, Vec<u8>), String>;

/// Sends sheets of `sizes` to the printer; `draw` gives one as pixels.
#[cfg_attr(not(windows), allow(unused_variables))]
fn send(
    settings: &PrinterSettings,
    to: &Target,
    sizes: &[(f32, f32)],
    draw: Draw<'_>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use bo_winchrome::printer;
        let base = settings
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .get(&to.printer)
            .cloned();
        let sides = match to.sides {
            None => printer::Sides::Driver,
            Some(Sides::One) => printer::Sides::One,
            Some(Sides::LongEdge) => printer::Sides::LongEdge,
            Some(Sides::ShortEdge) => printer::Sides::ShortEdge,
        };
        printer::print(
            &to.printer,
            &to.title,
            sizes,
            base.as_ref(),
            sides,
            None,
            &mut |i, scale| {
                draw(i, scale).map(|(width, height, rgba)| printer::Sheet {
                    width,
                    height,
                    rgba,
                })
            },
        )
    }
    #[cfg(not(windows))]
    {
        Err("no printer on this system".into())
    }
}

/// Prints a job (JSON `bo_engine::print::PrintOptions`) of a document or a presentation.
#[tauri::command(async)]
pub(crate) fn engine_print_to(
    state: EngineState,
    settings: State<'_, PrinterSettings>,
    json: String,
    to: Target,
) -> Result<(), String> {
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    let sheets = e.print_job(&json).map_err(|e| e.to_string())?;
    let sizes: Vec<_> = sheets.iter().map(|s| (s.width, s.height)).collect();
    send(&settings, &to, &sizes, &mut |i, scale| {
        let sheet = sheets.get(i).ok_or("no such sheet")?;
        e.sheet_pixels(sheet, scale).map_err(|e| e.to_string())
    })
}

/// Prints a job of a workbook.
#[tauri::command(async)]
pub(crate) fn sheet_print_to(
    state: SheetState,
    settings: State<'_, PrinterSettings>,
    json: String,
    to: Target,
) -> Result<(), String> {
    let mut e = state.0.lock().map_err(|e| e.to_string())?;
    crate::clock::tell(&mut e);
    let sheets = e.print_job(&json).map_err(|e| e.to_string())?;
    let sizes: Vec<_> = sheets.iter().map(|s| (s.width, s.height)).collect();
    send(&settings, &to, &sizes, &mut |i, scale| {
        let sheet = sheets.get(i).ok_or("no such sheet")?;
        e.sheet_pixels(sheet, scale).map_err(|e| e.to_string())
    })
}

/// Shows a file in the file manager, selected where that can be asked for.
#[tauri::command(async)]
pub(crate) fn reveal_file(path: String) -> Result<(), String> {
    let path = std::path::Path::new(&path);
    if !path.is_absolute() || !path.is_file() {
        return Err("the file is not there any more".into());
    }
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        // Explorer reads the path itself; a file name cannot hold a quotation mark.
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// When a file was made and last written, in milliseconds since 1970.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileTimes {
    modified: Option<u64>,
    created: Option<u64>,
}

/// The times the file system keeps of a file, for one whose properties have none.
#[tauri::command(async)]
pub(crate) fn file_times(path: String) -> Result<FileTimes, String> {
    let path = std::path::Path::new(&path);
    if !path.is_absolute() {
        return Err("no such file".into());
    }
    let data = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok(FileTimes {
        modified: since_1970(data.modified()),
        created: since_1970(data.created()),
    })
}

fn since_1970(t: std::io::Result<std::time::SystemTime>) -> Option<u64> {
    let since = t.ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// A folder in the Open page.
#[derive(Debug, Serialize)]
pub(crate) struct FolderEntry {
    name: String,
    path: String,
}

/// A file in the Open page; `modified` in milliseconds since 1970.
#[derive(Debug, Serialize)]
pub(crate) struct FileEntry {
    name: String,
    path: String,
    modified: Option<u64>,
}

/// What a folder holds.
#[derive(Debug, Serialize)]
pub(crate) struct FolderContents {
    path: String,
    up: Option<String>,
    folders: Vec<FolderEntry>,
    files: Vec<FileEntry>,
}

/// Most entries of a folder that are shown.
const MOST_ENTRIES: usize = 2000;

/// Folders and files with one of `extensions` (`.xlsx`) in `path`; an empty path: the user's
/// documents. Hidden entries and lock files (`~$…`) are left out.
#[tauri::command(async)]
pub(crate) fn list_folder(
    app: tauri::AppHandle,
    path: String,
    extensions: Vec<String>,
) -> Result<FolderContents, String> {
    use tauri::Manager;
    let folder = if path.is_empty() {
        app.path().document_dir().map_err(|e| e.to_string())?
    } else {
        std::path::PathBuf::from(path)
    };
    read_entries(&folder, &extensions)
}

fn read_entries(folder: &std::path::Path, extensions: &[String]) -> Result<FolderContents, String> {
    if !folder.is_absolute() {
        return Err("no such folder".into());
    }
    let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(folder)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        if folders.len() + files.len() >= MOST_ENTRIES {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = text(&entry.path());
        let Ok(data) = entry.metadata() else { continue };
        if hidden(&name, &data) {
            continue;
        }
        if data.is_dir() {
            folders.push(FolderEntry { name, path });
        } else if extensions
            .iter()
            .any(|e| name.to_lowercase().ends_with(&e.to_lowercase()))
        {
            files.push(FileEntry {
                name,
                path,
                modified: since_1970(data.modified()),
            });
        }
    }
    folders.sort_by_key(|f| f.name.to_lowercase());
    files.sort_by_key(|f| std::cmp::Reverse(f.modified));
    Ok(FolderContents {
        path: text(folder),
        up: folder.parent().map(text),
        folders,
        files,
    })
}

fn hidden(name: &str, data: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    let marked = {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
        data.file_attributes() & 0x6 != 0
    };
    #[cfg(not(windows))]
    let marked = {
        let _ = data;
        false
    };
    marked || name.starts_with('.') || name.starts_with("~$")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_shows_its_folders_and_the_files_of_the_app() {
        let dir = std::env::temp_dir().join(format!("bo-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        for f in ["a.XLSX", "b.docx", "~$a.xlsx", ".c.xlsx"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let r = read_entries(&dir, &[".xlsx".into()]).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            r.folders.iter().map(|f| &f.name).collect::<Vec<_>>(),
            ["Sub"]
        );
        assert_eq!(
            r.files.iter().map(|f| &f.name).collect::<Vec<_>>(),
            ["a.XLSX"]
        );
        assert!(r.files[0].modified.is_some() && r.up.is_some());
        assert!(read_entries(std::path::Path::new("sub"), &[]).is_err());
    }

    use super::*;

    #[test]
    fn the_page_names_the_target() {
        let t: Target =
            serde_json::from_str(r#"{"printer":"P","title":"T","sides":"longEdge"}"#).unwrap();
        assert!(matches!(t.sides, Some(Sides::LongEdge)));
        assert_eq!((t.printer.as_str(), t.title.as_str()), ("P", "T"));
        let t: Target = serde_json::from_str(r#"{"printer":"P","title":"T"}"#).unwrap();
        assert!(t.sides.is_none());
    }

    #[test]
    fn only_a_file_that_exists_is_shown() {
        assert!(reveal_file("relative.txt".into()).is_err());
        assert!(reveal_file("/no/such/file.xlsx".into()).is_err());
        assert!(file_times("relative.txt".into()).is_err());
    }

    #[test]
    fn a_file_knows_when_it_was_written() {
        let me = std::env::current_exe().unwrap();
        let t = file_times(me.to_string_lossy().into_owned()).unwrap();
        assert!(t.modified.unwrap() > 1_600_000_000_000);
    }
}
