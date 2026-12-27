//! One window for all documents (round 32), as in the reference: a PDF opened from Explorer
//! while the app runs becomes a tab of its window, and files dropped on the window open too.
//! The starting process finds the running window by a property named after the app and the
//! user's data folder, hands it the paths with `WM_COPYDATA` and ends. "Allow multiple
//! instances" in Preferences, or `BLUEOFFICE_MULTI=1`, gives every start its own window.
//! Win32 calls only; the window procedure is subclassed like in `reader_autoscroll.rs`.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::WAIT_ABANDONED;
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CallWindowProcW, EnumWindows, GetPropW, GetWindowThreadProcessId,
    IsIconic, PostMessageW, RemovePropW, SendMessageTimeoutW, SetForegroundWindow, SetPropW,
    SetWindowLongPtrW, ShowWindow, GWLP_WNDPROC, SMTO_ABORTIFHUNG, SW_RESTORE, WM_COPYDATA,
    WM_DROPFILES, WM_NCACTIVATE, WM_NCDESTROY, WM_TIMER, WNDPROC,
};

/// Marks our messages ("BP32").
const MAGIC: usize = 0x4250_3332;
/// The window's tick timer (win32.rs `TICK_TIMER`).
const TICK_TIMER: usize = 2;
/// How long a start waits for another one that is making its window, and for its answer (ms).
const WAIT: u32 = 10_000;
/// Longest message taken, in bytes, and most files of a drop.
const LONGEST: u32 = 1 << 20;
const MOST: u32 = 200;

static OLD_PROC: AtomicIsize = AtomicIsize::new(0);
/// The mutex held until the window can be found.
static STARTING: AtomicIsize = AtomicIsize::new(0);
static COMING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// The window is the active one.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the window is the active one.
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Name of the window property for `app` with the data folder `home`.
fn key(app: &str, home: &str) -> String {
    // FNV-1a: the same in every build, which `DefaultHasher` does not promise.
    let h = home
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("BluePdf32-{app}-{h:016x}")
}

fn own_key(app: &str) -> Vec<u16> {
    wide(&key(
        app,
        &std::env::var("LOCALAPPDATA").unwrap_or_default(),
    ))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Paths as one text (a path has no line break).
fn pack(files: &[PathBuf]) -> Vec<u16> {
    let v: Vec<String> = files
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    v.join("\n").encode_utf16().collect()
}

fn unpack(text: &[u16]) -> Vec<PathBuf> {
    String::from_utf16_lossy(text)
        .lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect()
}

/// Whether the preferences `prefs` let every start have its own window.
pub fn own_window(prefs: Option<&str>) -> bool {
    std::env::var_os("BLUEOFFICE_MULTI").is_some()
        || prefs.is_some_and(|t| t.lines().any(|l| l.trim() == "multiInstance=1"))
}

struct Find {
    key: Vec<u16>,
    found: HWND,
}

extern "system" fn look(hwnd: HWND, state: LPARAM) -> BOOL {
    // SAFETY: `state` is the `Find` of the `EnumWindows` call that runs this.
    unsafe {
        let f = &mut *(state.0 as *mut Find);
        if GetPropW(hwnd, PCWSTR(f.key.as_ptr())).is_invalid() {
            return true.into();
        }
        f.found = hwnd;
    }
    false.into()
}

/// Give `files` to the window of `app` that is open already; `true` when it took them and this
/// process has nothing left to do. Else this process makes the window: others wait for it.
pub fn hand_over(app: &str, files: &[PathBuf]) -> bool {
    let mut f = Find {
        key: own_key(app),
        found: HWND::default(),
    };
    let mutex = wide(&format!(
        "Local\\{}",
        String::from_utf16_lossy(&f.key[..f.key.len() - 1])
    ));
    // SAFETY: plain Win32 calls; the strings and the message live until the calls return.
    unsafe {
        let Ok(lock) = CreateMutexW(None, false, PCWSTR(mutex.as_ptr())) else {
            return false;
        };
        let got = WaitForSingleObject(lock, WAIT);
        let held = got == WAIT_OBJECT_0 || got == WAIT_ABANDONED;
        let _ = EnumWindows(Some(look), LPARAM(std::ptr::from_mut(&mut f) as isize));
        let taken = !f.found.is_invalid() && send(f.found, files);
        if taken || !held {
            if held {
                let _ = ReleaseMutex(lock);
            }
            let _ = CloseHandle(lock);
        } else {
            STARTING.store(lock.0 as isize, Ordering::Relaxed);
        }
        taken
    }
}

/// # Safety
/// Plain Win32 calls on another process's window.
unsafe fn send(to: HWND, files: &[PathBuf]) -> bool {
    let text = pack(files);
    let data = COPYDATASTRUCT {
        dwData: MAGIC,
        cbData: u32::try_from(text.len() * 2).unwrap_or(0),
        lpData: text.as_ptr().cast_mut().cast(),
    };
    let mut answer = 0;
    // SAFETY: `data` and `text` outlive the call, which waits for the answer.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(to, Some(&raw mut pid));
        // This process was started by the user: it may pass the foreground on.
        let _ = AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(
            to,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            WAIT,
            Some(&raw mut answer),
        );
    }
    answer == 1
}

/// The window of `app` was made (after `reader_autoscroll::install`).
pub fn install(hwnd: isize, app: &str) {
    let key = own_key(app);
    let hwnd = HWND(hwnd as _);
    // SAFETY: the window belongs to this thread; the new procedure forwards every other message
    // to the old one. The mutex was taken on this thread.
    unsafe {
        let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ as *const () as isize);
        OLD_PROC.store(old, Ordering::Relaxed);
        let _ = SetPropW(hwnd, PCWSTR(key.as_ptr()), Some(HANDLE(1 as _)));
        if let Ok(mut k) = KEY.lock() {
            *k = key;
        }
        DragAcceptFiles(hwnd, true);
        let lock = STARTING.swap(0, Ordering::Relaxed);
        if lock != 0 {
            let lock = HANDLE(lock as _);
            let _ = ReleaseMutex(lock);
            let _ = CloseHandle(lock);
        }
    }
}

static KEY: Mutex<Vec<u16>> = Mutex::new(Vec::new());

/// Files that came since the last call.
pub fn take() -> Vec<PathBuf> {
    COMING
        .lock()
        .map_or_else(|_| Vec::new(), |mut v| std::mem::take(&mut *v))
}

fn come(hwnd: HWND, files: Vec<PathBuf>) {
    if let Ok(mut v) = COMING.lock() {
        v.extend(files);
    }
    // SAFETY: posting to this thread's window.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_TIMER, WPARAM(TICK_TIMER), LPARAM(0));
    }
}

fn dropped(drop: HDROP) -> Vec<PathBuf> {
    let mut out = Vec::new();
    // SAFETY: `drop` is the handle of a `WM_DROPFILES` message, freed at the end.
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, None).min(MOST);
        for i in 0..n {
            let mut buf = vec![0_u16; DragQueryFileW(drop, i, None) as usize + 1];
            let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(
                &buf[..len.min(buf.len())],
            )));
        }
        DragFinish(drop);
    }
    out.retain(|p: &PathBuf| Path::is_file(p));
    out
}

extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_DROPFILES => {
            come(hwnd, dropped(HDROP(wparam.0 as _)));
            return LRESULT(0);
        }
        WM_COPYDATA if lparam.0 != 0 => {
            // SAFETY: the system copied the structure and its data for this call.
            let text = unsafe {
                let d = &*(lparam.0 as *const COPYDATASTRUCT);
                if d.dwData != MAGIC || d.cbData > LONGEST {
                    return LRESULT(0);
                }
                let mut text = vec![0_u16; d.cbData as usize / 2];
                if !text.is_empty() && !d.lpData.is_null() {
                    let bytes = text.len() * 2;
                    std::ptr::copy_nonoverlapping(
                        d.lpData.cast::<u8>(),
                        text.as_mut_ptr().cast::<u8>(),
                        bytes,
                    );
                }
                text
            };
            // SAFETY: this thread's window; the sender passed the foreground on.
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                if std::env::var_os("BLUEOFFICE_SHOW_NOACTIVATE").is_none() {
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            come(hwnd, unpack(&text));
            return LRESULT(1);
        }
        WM_NCACTIVATE => {
            ACTIVE.store(wparam.0 != 0, Ordering::Relaxed);
            // The title is drawn again on the next tick.
            come(hwnd, Vec::new());
        }
        WM_NCDESTROY => {
            if let Ok(k) = KEY.lock() {
                // SAFETY: this thread's window and a property it was given.
                unsafe {
                    let _ = RemovePropW(hwnd, PCWSTR(k.as_ptr()));
                }
            }
        }
        _ => {}
    }
    let old = OLD_PROC.load(Ordering::Relaxed);
    // SAFETY: `old` is the procedure the window had before `install`.
    unsafe {
        let old: WNDPROC = std::mem::transmute::<isize, WNDPROC>(old);
        CallWindowProcW(old, hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_travel_and_each_profile_has_its_own_window() {
        let files = [
            PathBuf::from(r"C:\Tài liệu\hợp đồng, 2.pdf"),
            PathBuf::from(r"D:\b.pdf"),
        ];
        assert_eq!(unpack(&pack(&files)), files);
        assert_eq!(unpack(&pack(&[])), Vec::<PathBuf>::new());
        // Only whole paths: the other process may stand in another folder.
        assert_eq!(
            unpack(&pack(&[PathBuf::from("b.pdf")])),
            Vec::<PathBuf>::new()
        );
        assert_eq!(
            key("BlueReader", r"C:\Users\A"),
            key("BlueReader", r"c:\users\a")
        );
        assert_ne!(
            key("BlueReader", r"C:\Users\A"),
            key("BlueEditor", r"C:\Users\A")
        );
        assert_ne!(
            key("BlueReader", r"C:\Users\A"),
            key("BlueReader", r"D:\profile")
        );
        assert!(own_window(Some("zoom=0\nmultiInstance=1\n")));
        assert!(!own_window(Some("multiInstance=0\n")) && !own_window(None));
    }
}
