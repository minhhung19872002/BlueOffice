//! Files handled one after another away from the window (round 28): where the results go, how
//! they are written, and a thread that works through a list. The window asks for the answers
//! on its tick.
use bo_pdfread::PdfDocument;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// Output Options: the folder (`None`: that of each file), text put before and after the name,
/// and whether files that exist are replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Output28 {
    pub folder: Option<PathBuf>,
    pub before: String,
    pub after: String,
    pub overwrite: bool,
}

impl Default for Output28 {
    fn default() -> Self {
        Self {
            folder: None,
            before: String::new(),
            after: String::new(),
            overwrite: true,
        }
    }
}

/// Whether `s` can be part of a file name.
pub(crate) fn name_ok(s: &str) -> bool {
    !s.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && !s.contains(char::is_control)
}

impl Output28 {
    /// Where the result for `from` goes.
    pub(crate) fn target(&self, from: &Path) -> PathBuf {
        let stem = from.file_stem().unwrap_or_default().to_string_lossy();
        let name = format!("{}{stem}{}.pdf", self.before, self.after);
        match &self.folder {
            Some(dir) => dir.join(name),
            None => from.with_file_name(name),
        }
    }
}

/// Write `bytes` to `to` as a whole: a file that is replaced is never left half written.
pub(crate) fn write_whole(to: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut part = to.file_name().unwrap_or_default().to_os_string();
    part.push(".part");
    let part = to.with_file_name(part);
    let r = std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, to));
    r.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })
}

/// Open a file for unattended work; a file that needs a password or is signed is refused, with
/// the key of the reason.
pub(crate) fn open_plain(path: &Path) -> Result<(PdfDocument, usize), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if PdfDocument::needs_password(&bytes) {
        return Err("pdfEditor.passwordProtected".into());
    }
    let size = bytes.len();
    // A changed file would break its signatures (ISO 32000-2, 12.8.1).
    let signed = bytes.windows(10).any(|w| w == b"/ByteRange");
    if signed {
        return Err("pdfRound28.signedFile".into());
    }
    Ok((
        PdfDocument::open(bytes, bo_pdfread::standard_fonts())?,
        size,
    ))
}

/// A list being worked through on a thread; dropping it stops after the file in hand.
pub(crate) struct Job28<T> {
    rx: Receiver<(usize, T)>,
    stop: Arc<AtomicBool>,
}

impl<T> std::fmt::Debug for Job28<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job28")
    }
}

impl<T> Drop for Job28<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl<T: Send + 'static> Job28<T> {
    /// Run `work` for each of `items`, with its place in the list.
    pub(crate) fn start<I: Send + 'static>(
        items: Vec<I>,
        mut work: impl FnMut(&I) -> T + Send + 'static,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let halt = Arc::clone(&stop);
        std::thread::spawn(move || {
            for (k, i) in items.iter().enumerate() {
                if halt.load(Ordering::Relaxed) || tx.send((k, work(i))).is_err() {
                    return;
                }
            }
        });
        Self { rx, stop }
    }

    /// Answers that came since the last call, and whether the work is over.
    pub(crate) fn take(&self) -> (Vec<(usize, T)>, bool) {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(a) => out.push(a),
                Err(TryRecvError::Empty) => return (out, false),
                Err(TryRecvError::Disconnected) => return (out, true),
            }
        }
    }
}

/// "25-12-2026 07:31" of a file's last change, in local time, and the same as a PDF date.
pub(crate) fn changed(path: &Path) -> (String, String) {
    let ahead = crate::reader_window::panels8::UTC_OFFSET.load(Ordering::Relaxed);
    let when = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let secs = when
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    secs.map_or_else(Default::default, |s| dates(s, ahead))
}

/// This moment as a PDF date in local time.
pub(crate) fn now28() -> String {
    let ahead = crate::reader_window::panels8::UTC_OFFSET.load(Ordering::Relaxed);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or_else(|_| String::new(), |d| dates(d.as_secs(), ahead).1)
}

/// The two texts of `secs` since 1970 (UTC) in the zone `ahead` minutes before UTC; the PDF
/// date names the zone (ISO 32000-2 §7.9.4).
fn dates(secs: u64, ahead: i32) -> (String, String) {
    let at = secs as i64 + i64::from(ahead) * 60;
    let (days, rest) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, min, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    (
        format!("{d:02}-{m:02}-{y} {h:02}:{min:02}"),
        format!(
            "D:{y:04}{m:02}{d:02}{h:02}{min:02}{s:02}{}{:02}'{:02}'",
            if ahead < 0 { '-' } else { '+' },
            ahead.abs() / 60,
            ahead.abs() % 60
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_in_local_time() {
        // 2026-12-25 20:30:05 UTC.
        let t = 1_798_230_605;
        assert_eq!(dates(t, 0).0, "25-12-2026 20:30");
        let (shown, pdf) = dates(t, 420);
        assert_eq!(shown, "26-12-2026 03:30");
        assert_eq!(pdf, "D:20261226033005+07'00'");
        assert_eq!(dates(t, -210).1, "D:20261225170005-03'30'");
    }

    #[test]
    fn results_go_where_the_options_say() {
        let from = Path::new("C:/in/a.b.pdf");
        let mut o = Output28::default();
        assert_eq!(o.target(from), Path::new("C:/in/a.b.pdf"));
        o.before = "x-".into();
        o.after = "-small".into();
        o.folder = Some("D:/out".into());
        assert_eq!(o.target(from), Path::new("D:/out/x-a.b-small.pdf"));
        assert!(name_ok("a b-1") && !name_ok("a/b") && !name_ok("..\\x"));
    }

    #[test]
    fn a_list_is_worked_through_in_order_and_files_are_replaced_whole() {
        let job = Job28::start(vec![1, 2, 3], |n| n * 10);
        let mut got = Vec::new();
        loop {
            let (more, over) = job.take();
            got.extend(more);
            if over {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(got, [(0, 10), (1, 20), (2, 30)]);
        let dir = std::env::temp_dir().join(format!("bo-files28-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let to = dir.join("a.pdf");
        write_whole(&to, b"one").expect("written");
        write_whole(&to, b"two").expect("replaced");
        assert_eq!(std::fs::read(&to).expect("read"), b"two");
        assert_eq!(std::fs::read_dir(&dir).expect("list").count(), 1);
        assert!(changed(&to).1.starts_with("D:20"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
