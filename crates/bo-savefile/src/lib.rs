//! Writing a document to its file without ever leaving half a document behind.
//!
//! The new content goes to a temporary file in the same folder, is flushed to the disk and
//! then takes the place of the old file: a full disk, a crash or a power cut on the way leaves
//! the old file as it was. The file keeps its permissions and attributes. Where the folder or
//! the file system does not allow that (no right to create files, some network shares), the
//! file is written in place and [`Written::InPlace`] says so.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(windows)]
mod win32;

/// How a file was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// As a whole: at no time was there half a file.
    Whole,
    /// Over the old content, because the file could not be replaced: a crash while writing
    /// would have damaged it.
    InPlace,
}

/// Writes `bytes` to `path`, a new file or over the old one. On an error the old file is as it
/// was, or, if writing in place failed half way, the error names the file with the new content.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<Written> {
    write_with(
        path,
        &mut |f| f.write_all(bytes),
        bytes.len() as u64,
        replace,
    )
}

/// [`write`] for content of `len` bytes that `put` puts out piece by piece (again, should the
/// file have to be written in place).
pub fn write_from(
    path: &Path,
    len: u64,
    put: &mut dyn FnMut(&mut dyn io::Write) -> io::Result<()>,
) -> io::Result<Written> {
    write_with(path, put, len, replace)
}

type Replace = fn(&Path, &Path, bool) -> io::Result<()>;

fn write_with(
    path: &Path,
    put: &mut dyn FnMut(&mut dyn io::Write) -> io::Result<()>,
    len: u64,
    replace: Replace,
) -> io::Result<Written> {
    let old = match fs::metadata(path) {
        Ok(m) if m.is_dir() => return Err(io::ErrorKind::IsADirectory.into()),
        Ok(m) if m.permissions().readonly() => {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(m) => Some(m),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    // A link keeps pointing at its file.
    let target = if old.is_some() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
    } else {
        path.to_owned()
    };
    let (temp, mut file) = match create_beside(&target) {
        Ok(t) => t,
        // No place for a second file here: nothing is written yet.
        Err(e) if e.kind() == io::ErrorKind::StorageFull => return Err(e),
        Err(_) => {
            write_in_place(&target, put, len)?;
            return Ok(Written::InPlace);
        }
    };
    let content = put(&mut file)
        .and_then(|()| flush(&file))
        .and_then(|()| file.metadata())
        .and_then(|m| {
            // Not in place of the old file when something is missing.
            let whole = m.len() == len;
            (whole.then_some(())).ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
        });
    drop(file);
    if let Err(e) = content {
        // The disk is full or gone: the document is untouched, only our own file goes.
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    #[cfg(unix)]
    if let Some(m) = &old {
        let _ = fs::set_permissions(&temp, m.permissions());
    }
    if replace(&target, &temp, old.is_some()).is_ok() {
        #[cfg(windows)]
        if let Some(m) = &old {
            keep_attributes(&target, m);
        }
        return Ok(Written::Whole);
    }
    // Another program holds the file open, or the file system cannot replace files. The
    // complete temporary file stays until the document is written, under a name that tells
    // what it is: should the program end half way, it is next to the damaged document.
    let temp = show(&temp, &target);
    match write_in_place(&target, put, len) {
        Ok(()) => {
            let _ = fs::remove_file(&temp);
            Ok(Written::InPlace)
        }
        Err(InPlaceError::Untouched(e)) => {
            let _ = fs::remove_file(&temp);
            Err(e)
        }
        Err(InPlaceError::Damaged(e)) => Err(io::Error::new(
            e.kind(),
            format!("{e} (the saved content is in {})", temp.display()),
        )),
    }
}

/// Why writing in place failed, and whether the old content is still there.
enum InPlaceError {
    Untouched(io::Error),
    Damaged(io::Error),
}

impl From<InPlaceError> for io::Error {
    fn from(e: InPlaceError) -> Self {
        match e {
            InPlaceError::Untouched(e) | InPlaceError::Damaged(e) => e,
        }
    }
}

fn write_in_place(
    path: &Path,
    put: &mut dyn FnMut(&mut dyn io::Write) -> io::Result<()>,
    need: u64,
) -> Result<(), InPlaceError> {
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(InPlaceError::Untouched)?;
    // The room is asked for first: a full disk is noticed before the old content is gone.
    let len = f.metadata().map_err(InPlaceError::Untouched)?.len();
    if need > len {
        f.set_len(need).map_err(|e| {
            let _ = f.set_len(len);
            InPlaceError::Untouched(e)
        })?;
    }
    put(&mut f)
        .and_then(|()| f.set_len(need))
        .and_then(|()| flush(&f))
        .map_err(InPlaceError::Damaged)
}

/// To the disk; a file system that has no such call is not an error.
fn flush(f: &File) -> io::Result<()> {
    match f.sync_all() {
        Err(e) if is_unsupported(&e) => Ok(()),
        r => r,
    }
}

fn is_unsupported(e: &io::Error) -> bool {
    // ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED on Windows; EINVAL elsewhere.
    let codes: &[i32] = if cfg!(windows) { &[1, 50] } else { &[22] };
    e.kind() == io::ErrorKind::Unsupported || e.raw_os_error().is_some_and(|c| codes.contains(&c))
}

/// A temporary file nobody has written to for so long was left by a program that ended.
const LEFT: Duration = Duration::from_secs(600);

fn create_beside(path: &Path) -> io::Result<(PathBuf, File)> {
    // Short, as the document's name may already be as long as allowed, but the same for every
    // save of a document: what a crash left there is found and used again.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let hash = (name.to_lowercase().bytes()).fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
    for n in 0..16 {
        let temp = path.with_file_name(format!("~bo{hash:08x}-{n:x}.tmp"));
        if is_left(&temp) {
            let _ = fs::remove_file(&temp);
        }
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(f) => return Ok((temp, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Removes from `dir` the temporary files of programs that ended while saving there.
pub fn clean(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("~bo") && name.ends_with(".tmp") && is_left(&e.path()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn is_left(temp: &Path) -> bool {
    let age = fs::symlink_metadata(temp)
        .ok()
        .filter(fs::Metadata::is_file)
        .and_then(|m| m.modified().ok()?.elapsed().ok());
    age.is_some_and(|a| a > LEFT)
}

/// Gives `temp` a name next to that of `path` that people find and can open; `temp` where that
/// is not possible.
fn show(temp: &Path, path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    for n in 1..100 {
        let shown = path.with_file_name(format!("{stem} (saved copy {n}){ext}"));
        if !shown.exists() && fs::rename(temp, &shown).is_ok() {
            return shown;
        }
    }
    temp.to_owned()
}

/// `new` takes the place of `old` (which may not exist yet).
fn replace(old: &Path, new: &Path, exists: bool) -> io::Result<()> {
    #[cfg(windows)]
    if exists {
        // In one step, so that there is a file under that name at any moment.
        return in_one_step(old, new).or_else(|_| win32::replace(old, new));
    }
    #[cfg(not(windows))]
    let _ = exists;
    fs::rename(new, old)
}

/// `new` first gets what belongs to the file `old`, then its name: never a moment without a file.
#[cfg(windows)]
fn in_one_step(old: &Path, new: &Path) -> io::Result<()> {
    use std::os::windows::fs::{FileTimesExt as _, MetadataExt as _};
    /// `FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_ENCRYPTED`: only `ReplaceFileW` keeps them.
    const PACKED: u32 = 0x800 | 0x4000;
    let was = fs::metadata(old)?;
    let is = fs::metadata(new)?;
    if (was.file_attributes() ^ is.file_attributes()) & PACKED != 0 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    win32::take_over(old, new)?;
    let f = OpenOptions::new().write(true).open(new)?;
    f.set_times(fs::FileTimes::new().set_created(was.created()?))?;
    drop(f);
    fs::rename(new, old)
}

/// Hidden, system, not indexed: `ReplaceFileW` need not keep all of them.
#[cfg(windows)]
fn keep_attributes(path: &Path, old: &fs::Metadata) {
    use std::os::windows::fs::MetadataExt as _;
    let want = old.file_attributes();
    if fs::metadata(path).is_ok_and(|m| m.file_attributes() != want) {
        let _ = win32::set_attributes(path, want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bo-savefile-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("dir");
        d
    }

    fn files(d: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(d)
            .expect("list")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn refused(_: &Path, _: &Path, _: bool) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }

    #[test]
    fn writes_new_files_and_over_old_ones_and_leaves_nothing_behind() {
        let d = dir("plain");
        let p = d.join("Báo cáo.docx");
        assert_eq!(write(&p, b"first").expect("new"), Written::Whole);
        assert_eq!(write(&p, b"2").expect("over"), Written::Whole);
        assert_eq!(fs::read(&p).expect("read"), b"2");
        assert_eq!(files(&d), ["Báo cáo.docx"]);
    }

    #[test]
    fn a_failed_write_leaves_the_document_as_it_was() {
        let d = dir("readonly");
        let p = d.join("a.docx");
        fs::write(&p, b"old").expect("old");
        let mut perm = fs::metadata(&p).expect("meta").permissions();
        perm.set_readonly(true);
        fs::set_permissions(&p, perm.clone()).expect("read-only");
        assert!(write(&p, b"new").is_err());
        assert_eq!(fs::read(&p).expect("read"), b"old");
        assert_eq!(files(&d), ["a.docx"]);
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        fs::set_permissions(&p, perm).expect("writable");
        assert!(write(&d.join("gone").join("a.docx"), b"x").is_err());
        assert!(write(&d, b"x").is_err());
    }

    #[test]
    fn content_that_is_too_short_does_not_replace_the_document() {
        let d = dir("short");
        let p = d.join("a.docx");
        fs::write(&p, b"old").expect("old");
        assert!(write_from(&p, 9, &mut |f| f.write_all(b"new")).is_err());
        assert_eq!(fs::read(&p).expect("read"), b"old");
        assert_eq!(files(&d), ["a.docx"]);
    }

    #[test]
    fn what_a_crash_left_is_used_again() {
        let d = dir("left");
        let p = d.join("a.docx");
        let (temp, f) = create_beside(&p).expect("first");
        // Of a save that is still running: another name.
        let (other, _) = create_beside(&p).expect("second");
        assert_ne!(temp, other);
        let old = std::time::SystemTime::now() - LEFT - Duration::from_secs(1);
        f.set_modified(old).expect("old");
        drop(f);
        let (again, f) = create_beside(&p).expect("again");
        assert_eq!(again, temp);
        f.set_modified(old).expect("old");
        drop(f);
        fs::write(&p, b"old").expect("document");
        clean(&d);
        assert!(p.exists() && other.exists() && !temp.exists());
    }

    #[test]
    fn a_save_that_breaks_off_in_place_leaves_the_whole_content_beside_it() {
        let d = dir("beside");
        let p = d.join("a.docx");
        fs::write(&p, b"a longer old document").expect("old");
        let mut turn = 0;
        // The disk goes away the second time: while the document itself is written.
        let mut put = |f: &mut dyn io::Write| {
            turn += 1;
            f.write_all(b"n")?;
            if turn == 2 {
                return Err(io::ErrorKind::Other.into());
            }
            f.write_all(b"ew")
        };
        let e = write_with(&p, &mut put, 3, refused).expect_err("broken off");
        assert!(e.to_string().contains("a (saved copy 1).docx"), "{e}");
        assert_eq!(files(&d), ["a (saved copy 1).docx", "a.docx"]);
        let copy = fs::read(d.join("a (saved copy 1).docx")).expect("copy");
        assert_eq!(copy, b"new");
    }

    /// A full disk, as the file system reports it: nothing of the document is touched.
    #[test]
    fn a_full_disk_or_a_folder_that_went_away_leaves_the_document() {
        for kind in [
            io::ErrorKind::StorageFull,
            io::ErrorKind::QuotaExceeded,
            io::ErrorKind::NetworkUnreachable,
            io::ErrorKind::NotConnected,
        ] {
            let d = dir("full");
            let p = d.join("a.docx");
            fs::write(&p, b"old").expect("old");
            let mut room = 5;
            let mut put = |f: &mut dyn io::Write| {
                for b in b"new content" {
                    if room == 0 {
                        return Err(kind.into());
                    }
                    room -= 1;
                    f.write_all(&[*b])?;
                }
                Ok(())
            };
            let e = write_from(&p, 11, &mut put).expect_err("no room");
            assert_eq!(e.kind(), kind);
            assert_eq!(fs::read(&p).expect("read"), b"old");
            assert_eq!(files(&d), ["a.docx"]);
        }
    }

    #[test]
    fn a_folder_that_is_gone_is_an_error_and_not_made_again() {
        let d = dir("gone");
        let p = d.join("share").join("a.docx");
        fs::create_dir(d.join("share")).expect("share");
        write(&p, b"old").expect("saved");
        fs::rename(d.join("share"), d.join("away")).expect("goes away");
        assert!(write(&p, b"new").is_err());
        assert_eq!(files(&d), ["away"]);
        fs::rename(d.join("away"), d.join("share")).expect("comes back");
        assert_eq!(fs::read(&p).expect("read"), b"old");
        write(&p, b"new").expect("saved");
        assert_eq!(files(&d.join("share")), ["a.docx"]);
    }

    #[test]
    fn says_so_when_the_file_can_only_be_written_in_place() {
        let d = dir("inplace");
        let p = d.join("a.docx");
        fs::write(&p, b"a longer old document").expect("old");
        assert_eq!(
            write_with(&p, &mut |f| f.write_all(b"new"), 3, refused).expect("written"),
            Written::InPlace
        );
        assert_eq!(fs::read(&p).expect("read"), b"new");
        assert_eq!(
            write_with(&p, &mut |f| f.write_all(b"longer than before"), 18, refused)
                .expect("written"),
            Written::InPlace
        );
        assert_eq!(fs::read(&p).expect("read"), b"longer than before");
        assert_eq!(files(&d), ["a.docx"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_is_not_damaged() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let d = dir("held");
        let p = d.join("a.docx");
        fs::write(&p, b"old").expect("old");
        // Shared for reading only.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&p)
            .expect("held");
        assert!(write(&p, b"new").is_err());
        drop(held);
        assert_eq!(fs::read(&p).expect("read"), b"old");
        assert_eq!(files(&d), ["a.docx"]);
        // Shared for writing, not for replacing: written in place.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(&p)
            .expect("held");
        assert_eq!(write(&p, b"new").expect("written"), Written::InPlace);
        drop(held);
        assert_eq!(fs::read(&p).expect("read"), b"new");
        assert_eq!(files(&d), ["a.docx"]);
    }

    #[cfg(windows)]
    #[test]
    fn keeps_hidden_streams_creation_time_and_permissions() {
        use std::os::windows::fs::MetadataExt as _;
        use std::process::Command;
        let d = dir("keeps");
        let p = d.join("a.docx");
        fs::write(&p, b"old").expect("old");
        // The download mark is an alternate stream.
        let mark = d.join("a.docx:Zone.Identifier");
        fs::write(&mark, b"[ZoneTransfer]\r\nZoneId=3\r\n").expect("stream");
        let acl = |p: &Path| {
            let out = Command::new("icacls").arg(p).output().expect("icacls");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        // An entry of this file alone: Everyone may read.
        assert!(Command::new("icacls")
            .arg(&p)
            .args(["/grant", "*S-1-1-0:(R)"])
            .output()
            .expect("icacls")
            .status
            .success());
        win32::set_attributes(&p, 0x2 | 0x20).expect("hidden");
        let (before, rights) = (fs::metadata(&p).expect("meta"), acl(&p));
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(write(&p, b"new").expect("written"), Written::Whole);
        let after = fs::metadata(&p).expect("meta");
        assert_eq!(fs::read(&p).expect("read"), b"new");
        assert_eq!(after.file_attributes(), before.file_attributes());
        assert_eq!(after.creation_time(), before.creation_time());
        assert_eq!(acl(&p), rights);
        assert!(fs::read(&mark)
            .expect("mark")
            .starts_with(b"[ZoneTransfer]"));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_mode_and_the_link() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir("unix");
        let p = d.join("a.docx");
        fs::write(&p, b"old").expect("old");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).expect("mode");
        let link = d.join("link.docx");
        std::os::unix::fs::symlink(&p, &link).expect("link");
        assert_eq!(write(&link, b"new").expect("written"), Written::Whole);
        assert_eq!(fs::read(&p).expect("read"), b"new");
        assert_eq!(
            fs::metadata(&p).expect("meta").permissions().mode() & 0o777,
            0o640
        );
        assert!(fs::symlink_metadata(&link).expect("link").is_symlink());
    }
}
