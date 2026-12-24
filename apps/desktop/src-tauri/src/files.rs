//! Saving over the open file without asking, as office programs do.
//!
//! A window may write only to office files it has read or saved itself. A file another program
//! (or another window) changed in the meantime is not written: the editor asks instead.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// File types the editors write.
const TYPES: [&str; 14] = [
    "docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "pptx", "pptm", "potx", "odt",
    "ods", "odp",
];
const SHOWS: [&str; 3] = ["ppsx", "ppsm", "potm"];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    Some(Stamp {
        modified: m.modified().ok(),
        len: m.len(),
    })
}

fn writable_type(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| TYPES.contains(&e.as_str()) || SHOWS.contains(&e.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Replaced {
    Saved,
    Changed,
    Failed,
}

/// The files each window has read or saved, as they were then.
#[derive(Default)]
pub(crate) struct KnownFiles(Mutex<HashMap<(String, PathBuf), Stamp>>);

impl KnownFiles {
    /// `window` has just read or written `path`.
    pub(crate) fn note(&self, window: &str, path: &Path) {
        if let Some(s) = stamp(path).filter(|_| writable_type(path)) {
            self.map().insert((window.to_owned(), path.to_owned()), s);
        }
    }

    pub(crate) fn remove_window(&self, window: &str) {
        self.map().retain(|(w, _), _| w != window);
    }

    /// Writes `bytes` over `path`, whole or not at all.
    pub(crate) fn replace(&self, window: &str, path: &Path, bytes: &[u8]) -> Replaced {
        let known = self
            .map()
            .get(&(window.to_owned(), path.to_owned()))
            .copied();
        let (Some(known), Some(now)) = (known, stamp(path)) else {
            return Replaced::Failed;
        };
        if known != now {
            return Replaced::Changed;
        }
        match write_whole(path, bytes) {
            Ok(()) => {
                self.note(window, path);
                Replaced::Saved
            }
            Err(e) => {
                eprintln!("save: {e}");
                Replaced::Failed
            }
        }
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<(String, PathBuf), Stamp>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The new content goes to a file next to the old one, which it then replaces: a full disk
/// or a crash half way leaves the old file as it was.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::metadata(path)?.permissions().readonly() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    // A link keeps pointing at its file.
    let path = std::fs::canonicalize(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!("~{name}.{}.tmp", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&temp, &path));
    if written.is_err() {
        // Only our own temporary file; the document is untouched.
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bo-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn writes_over_a_file_the_window_opened() {
        let d = dir("own");
        let p = d.join("a.docx");
        std::fs::write(&p, b"old").unwrap();
        let k = KnownFiles::default();
        assert_eq!(
            k.replace("main", &p, b"x"),
            Replaced::Failed,
            "never opened"
        );
        k.note("main", &p);
        assert_eq!(
            k.replace("w2", &p, b"x"),
            Replaced::Failed,
            "another window's file"
        );
        assert_eq!(k.replace("main", &p, b"first"), Replaced::Saved);
        assert_eq!(k.replace("main", &p, b"second save"), Replaced::Saved);
        assert_eq!(std::fs::read(&p).unwrap(), b"second save");
        assert_eq!(
            std::fs::read_dir(&d).unwrap().count(),
            1,
            "no temporary file left"
        );
        k.remove_window("main");
        assert_eq!(k.replace("main", &p, b"x"), Replaced::Failed);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_file_changed_elsewhere_stays() {
        let d = dir("changed");
        let p = d.join("a.xlsx");
        std::fs::write(&p, b"old").unwrap();
        let k = KnownFiles::default();
        k.note("main", &p);
        k.note("w2", &p);
        assert_eq!(k.replace("w2", &p, b"from window two"), Replaced::Saved);
        assert_eq!(k.replace("main", &p, b"mine"), Replaced::Changed);
        assert_eq!(std::fs::read(&p).unwrap(), b"from window two");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(k.replace("w2", &p, b"x"), Replaced::Failed, "moved away");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn read_only_files_and_other_types_are_not_written() {
        let d = dir("types");
        let (p, exe) = (d.join("a.pptx"), d.join("a.exe"));
        std::fs::write(&p, b"old").unwrap();
        std::fs::write(&exe, b"old").unwrap();
        let k = KnownFiles::default();
        k.note("main", &p);
        k.note("main", &exe);
        assert_eq!(k.replace("main", &exe, b"x"), Replaced::Failed);
        let normal = std::fs::metadata(&p).unwrap().permissions();
        let mut locked = normal.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&p, locked).unwrap();
        assert_eq!(k.replace("main", &p, b"x"), Replaced::Failed);
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
        std::fs::set_permissions(&p, normal).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
}
