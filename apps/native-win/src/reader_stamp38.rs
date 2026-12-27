//! Whether a file is still the one that was opened or saved last: another window or program may
//! have written it since, and saving over that would lose it without a word.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

type Stamp = (SystemTime, u64);

static SEEN: Mutex<Option<HashMap<PathBuf, Stamp>>> = Mutex::new(None);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn key(path: &Path) -> PathBuf {
    path.to_string_lossy().to_lowercase().into()
}

/// Whether both name the same file, however they are written.
pub fn same(a: &Path, b: &Path) -> bool {
    key(a) == key(b)
}

/// `path` is about to be read, or was just written.
pub fn seen(path: &Path) {
    if let (Some(s), Ok(mut all)) = (stamp(path), SEEN.lock()) {
        all.get_or_insert_with(HashMap::new).insert(key(path), s);
    }
}

/// Another program wrote the file at `path` since. One that is gone is not changed: saving
/// makes it again.
pub fn changed(path: &Path) -> bool {
    let all = SEEN.lock().ok();
    let known = all.and_then(|a| a.as_ref()?.get(&key(path)).copied());
    known.is_some_and(|k| stamp(path).is_some_and(|now| now != k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_written_by_somebody_else_is_noticed() {
        let p = std::env::temp_dir().join(format!("bo-stamp38-{}.pdf", std::process::id()));
        std::fs::write(&p, b"one").expect("written");
        assert!(!changed(&p), "never opened");
        seen(&p);
        assert!(!changed(&p));
        std::fs::write(&p, b"another").expect("written");
        assert!(changed(&p));
        assert!(changed(Path::new(&p.to_string_lossy().to_uppercase())));
        seen(&p);
        assert!(!changed(&p));
        std::fs::remove_file(&p).expect("removed");
        assert!(!changed(&p));
    }
}
