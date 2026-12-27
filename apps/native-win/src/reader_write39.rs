//! Every way the PDF apps write a file the user chose. A file open in another tab is never
//! written over; the file of the document in front may be, and is then known as ours
//! ([`super::stamp38`]), so that the next Save does not blame another window for it.
use super::{open_pdf, stamp38, temp36};
use bo_savefile::Written;
use bo_ui::PdfWindow;
use std::io;
use std::path::{Path, PathBuf};

/// Whether `path` may be written; says so when it is open in another tab.
fn free(window: &mut dyn PdfWindow, path: &Path) -> bool {
    let taken = window.open_elsewhere(path);
    if taken {
        let text = window.text("pdfRecover38.otherTab", &[]);
        window.not_saved(&format!("{}: {text}", path.display()));
    }
    !taken
}

/// Whether `path` is the file of the document in front.
fn own(window: &dyn PdfWindow, path: &Path) -> bool {
    window.path().is_some_and(|p| stamp38::same(p, path))
}

fn put(
    window: &dyn PdfWindow,
    path: &Path,
    write: &dyn Fn(&Path) -> io::Result<Written>,
) -> io::Result<Written> {
    let how = write(path)?;
    if own(window, path) {
        stamp38::seen(path);
    }
    Ok(how)
}

/// Save: only over what was opened or saved last.
pub fn save(window: &mut dyn PdfWindow) {
    let Some(path) = window.path().map(Path::to_path_buf) else {
        return;
    };
    if stamp38::changed(&path) {
        let text = window.text("pdfRecover38.changed", &[]);
        window.not_saved(&text);
    } else {
        save_to(window, &path);
    }
}

/// Save As with the name chosen.
pub fn save_as(window: &mut dyn PdfWindow, path: PathBuf) {
    if save_to(window, &path) {
        window.set_path(path);
    }
}

fn save_to(window: &mut dyn PdfWindow, path: &Path) -> bool {
    if !free(window, path) {
        return false;
    }
    let Some(view) = window.view_mut() else {
        return false;
    };
    let kept = view.doc().keeps_deleted();
    // Unchanged parts of a large file go from the old file to the new one.
    let written = view.doc_mut().save_parts().and_then(|p| {
        bo_savefile::write_from(path, p.len() as u64, &mut |f| p.write_to(f))
            .map_err(|e| e.to_string())
    });
    match written {
        Ok(how) => {
            temp36::saved();
            stamp38::seen(path);
            if how == Written::InPlace {
                window.set_status(&format!("{}: written in place", path.display()));
            }
            if kept {
                window.kept_deleted(path);
            }
            true
        }
        Err(e) => {
            // Closing asks again instead of dropping what was not written.
            if let Some(view) = window.view_mut() {
                view.doc_mut().save_failed();
            }
            window.not_saved(&format!("{}: {e}", path.display()));
            false
        }
    }
}

/// Something made from the document (a smaller copy, an export): whether it was written.
pub fn result(
    window: &mut dyn PdfWindow,
    path: &Path,
    write: &dyn Fn(&Path) -> io::Result<Written>,
) -> bool {
    if !free(window, path) {
        return false;
    }
    match put(window, path, write) {
        Ok(_) => {
            window.set_status(&format!("{}", path.display()));
            true
        }
        Err(e) => {
            window.set_status(&format!("{}: {e}", path.display()));
            false
        }
    }
}

/// The document with a signature or a time stamp. Over its own file it takes the place of the
/// tab, which would otherwise write the unsigned document back; else it opens beside it.
pub fn signed(window: &mut dyn PdfWindow, path: &Path, parts: &bo_pdfread::Parts) -> bool {
    let instead = own(window, path);
    let len = parts.len() as u64;
    let write = |p: &Path| bo_savefile::write_from(p, len, &mut |f| parts.write_to(f));
    if !result(window, path, &write) {
        return false;
    }
    match open_pdf(path) {
        Ok(doc) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if instead {
                window.replace_front(doc, &name, path.to_path_buf());
            } else {
                window.open(doc, &name, Some(path.to_path_buf()));
            }
            true
        }
        Err(e) => {
            window.set_status(&e);
            false
        }
    }
}

/// Write `files`, `before` others having been written, and say how many there are.
pub fn many(window: &mut dyn PdfWindow, files: &[(PathBuf, Vec<u8>)], before: usize) {
    let mut done = before;
    for (path, bytes) in files {
        if !free(window, path) {
            window.files_written(false);
            return;
        }
        match put(window, path, &|p| bo_savefile::write(p, bytes)) {
            Ok(_) => done += 1,
            Err(e) => {
                window.set_status(&format!("{}: {e}", path.display()));
                window.files_written(false);
                return;
            }
        }
    }
    window.files_written(true);
    if let Some(d) = files.first().and_then(|f| f.0.parent()) {
        window.set_status(&format!("{done} × {}", d.display()));
    }
}

#[cfg(test)]
#[path = "reader_write39_tests.rs"]
mod tests;
