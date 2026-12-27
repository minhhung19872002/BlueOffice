//! Copies other programs open (attachments, the file sent to the printer): in a folder of this
//! process, gone when the window closes, or at the next start after a crash. They are read-only,
//! so that a program asks for another place instead of keeping changes here.
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

const PREFIX: &str = "BluePdf-";
/// The document on its way to the printer.
pub const PRINTED: &str = "print.pdf";
/// Held open while the folder is in use.
const LOCK: &str = "~in-use";
/// A folder without that file is being made just now, unless it is this old.
const YOUNG: Duration = Duration::from_secs(600);

static OWN: Mutex<Option<Folder>> = Mutex::new(None);

struct Folder {
    dir: PathBuf,
    lock: File,
    files: u32,
}

impl Folder {
    fn new(base: &Path) -> std::io::Result<Self> {
        let dir = base.join(format!("{PREFIX}{}", std::process::id()));
        // Of a crashed process that had the same number.
        clean_folder(&dir);
        fs::create_dir_all(&dir)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(dir.join(LOCK))?;
        Ok(Self {
            dir,
            lock,
            files: 0,
        })
    }

    fn put(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        // A folder each: two attachments may have the same name.
        self.files += 1;
        let dir = self.dir.join(self.files.to_string());
        fs::create_dir_all(&dir)?;
        let path = dir.join(name);
        fs::write(&path, bytes)?;
        let mut p = fs::metadata(&path)?.permissions();
        p.set_readonly(true);
        fs::set_permissions(&path, p)?;
        Ok(path)
    }

    /// Remove the copies called something else than `keep` that no program has open.
    fn drop_copies(&self, keep: &str) {
        let Ok(list) = fs::read_dir(&self.dir) else {
            return;
        };
        for e in list.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) && !e.path().join(keep).exists() {
                clean_folder(&e.path());
            }
        }
    }

    fn close(self) {
        drop(self.lock);
        clean_folder(&self.dir);
    }
}

/// Remove what is in `dir`, except files another program has open.
fn clean_folder(dir: &Path) {
    let Ok(list) = fs::read_dir(dir) else { return };
    for e in list.flatten() {
        let path = e.path();
        // Links are removed, not followed.
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            clean_folder(&path);
            continue;
        }
        if let Ok(m) = fs::symlink_metadata(&path) {
            let mut p = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = fs::set_permissions(&path, p);
        }
        let _ = fs::remove_file(&path);
    }
    let _ = fs::remove_dir(dir);
}

/// Remove what processes that ended without [`close`] left in `base`.
fn clean_left(base: &Path) {
    let Ok(list) = fs::read_dir(base) else { return };
    for e in list.flatten() {
        let name = e.file_name();
        let number = name.to_str().and_then(|n| n.strip_prefix(PREFIX));
        let ours = number.is_some_and(|n| n.parse::<u32>().is_ok());
        if !ours || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let free = match fs::remove_file(e.path().join(LOCK)) {
            Ok(()) => true,
            Err(e2) if e2.kind() == std::io::ErrorKind::NotFound => e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > YOUNG)),
            // In use.
            Err(_) => false,
        };
        if free {
            clean_folder(&e.path());
        }
    }
}

/// Write a copy called `name` for another program to open.
pub fn put(name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let mut own = OWN.lock().map_err(|e| e.to_string())?;
    if own.is_none() {
        *own = Some(Folder::new(&std::env::temp_dir()).map_err(|e| e.to_string())?);
    }
    let folder = own.as_mut().ok_or("no folder")?;
    (folder.put(name, bytes)).map_err(|e| format!("{name}: {e}"))
}

/// A new folder for a program that writes there itself (the scanner's).
pub fn folder() -> Result<PathBuf, String> {
    let mut own = OWN.lock().map_err(|e| e.to_string())?;
    if own.is_none() {
        *own = Some(Folder::new(&std::env::temp_dir()).map_err(|e| e.to_string())?);
    }
    let f = own.as_mut().ok_or("no folder")?;
    f.files += 1;
    let dir = f.dir.join(f.files.to_string());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Remove such a folder with what is in it.
pub fn remove(dir: &Path) {
    clean_folder(dir);
}

/// At the start, in the background: what a crash left.
pub fn clean() {
    std::thread::spawn(|| clean_left(&std::env::temp_dir()));
}

/// A document was saved: the copies of its attachments go, as one that was deleted from it must
/// not stay behind here. A file another program has open goes when the window closes; so does
/// the one for the printer, which may not have been read yet.
pub fn saved() {
    if let Ok(own) = OWN.lock() {
        if let Some(f) = own.as_ref() {
            f.drop_copies(PRINTED);
        }
    }
}

/// The window has closed.
pub fn close() {
    if let Some(f) = OWN.lock().ok().and_then(|mut o| o.take()) {
        f.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_go_with_their_process() {
        let base = std::env::temp_dir().join(format!("bo-temp36-{}", std::process::id()));
        fs::create_dir_all(&base).expect("base");
        let mut f = Folder::new(&base).expect("folder");
        let a = f.put("a.txt", b"one").expect("written");
        let b = f.put("a.txt", b"two").expect("written");
        assert_eq!(fs::read(&a).expect("there"), b"one");
        assert_eq!(fs::read(&b).expect("there"), b"two");
        assert!(fs::write(&a, b"changed").is_err());
        // In use: another start leaves it alone, and what is not ours.
        fs::write(base.join("BluePdf-notes"), b"x").expect("other");
        clean_left(&base);
        assert!(a.exists());
        // After Save the copies go, but not the one being printed.
        let c = f.put(PRINTED, b"page").expect("written");
        f.drop_copies(PRINTED);
        assert!(!a.exists() && !b.exists() && c.exists() && f.dir.join(LOCK).exists());
        let a = f.put("a.txt", b"one").expect("written");
        // After a crash the lock is free.
        drop(f.lock);
        clean_left(&base);
        assert!(!f.dir.exists());
        let mut f = Folder::new(&base).expect("folder");
        let a = f.put("a.txt", b"one").expect("written");
        f.close();
        assert!(!a.exists() && base.join("BluePdf-notes").exists());
        fs::remove_dir_all(&base).expect("clean");
    }
}
