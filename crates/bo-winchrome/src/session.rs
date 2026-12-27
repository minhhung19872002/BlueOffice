//! Sign-out, shutdown and restart of Windows while a window has unsaved changes: the window
//! says no with a reason, Windows shows it and lets the user go back or end the session anyway.
//! (`WM_QUERYENDSESSION`, `ShutdownBlockReasonCreate`.) All `unsafe` code of the module calls
//! documented Win32 functions on a window of the calling thread.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_ENDSESSION, WM_NCDESTROY, WM_QUERYENDSESSION,
};

const SUBCLASS: usize = 0x424F_5353; // "BOSS": BlueOffice session

struct Watched {
    /// Why the session must not end now; `None`: nothing would be lost.
    reason: Option<Vec<u16>>,
    /// The session wants to end and the window said no.
    asked: Rc<dyn Fn()>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<isize, Watched>> = RefCell::default();
}

fn hwnd(h: isize) -> HWND {
    h as HWND
}

/// Watches the end of the session for `window`; `asked` runs each time it was held back.
/// Call it on the thread of the window; `false` when Windows refused.
pub fn watch(window: isize, asked: impl Fn() + 'static) -> bool {
    WINDOWS.with_borrow_mut(|w| {
        w.insert(
            window,
            Watched {
                reason: None,
                asked: Rc::new(asked),
            },
        )
    });
    // SAFETY: `session_proc` stays valid for the life of the program; no reference data.
    unsafe { SetWindowSubclass(hwnd(window), Some(session_proc), SUBCLASS, 0) != 0 }
}

/// `watch` was called for `window` on this thread.
pub fn watched(window: isize) -> bool {
    WINDOWS.with_borrow(|w| w.contains_key(&window))
}

/// Whether ending the session would lose something in `window`: `reason` is what Windows shows.
/// Call it on the thread of the window.
pub fn hold(window: isize, reason: Option<&str>) {
    let none = reason.is_none();
    WINDOWS.with_borrow_mut(|w| {
        if let Some(w) = w.get_mut(&window) {
            w.reason = reason.map(|r| r.encode_utf16().chain(Some(0)).collect());
        }
    });
    if none {
        // Saved while Windows was waiting.
        // SAFETY: a window of this thread; without a reason the call does nothing.
        unsafe { ShutdownBlockReasonDestroy(hwnd(window)) };
    }
}

unsafe extern "system" fn session_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_QUERYENDSESSION => {
            let held = WINDOWS.with_borrow(|w| {
                let w = w.get(&(h as isize))?;
                Some((w.reason.clone()?, w.asked.clone()))
            });
            let Some((reason, asked)) = held else {
                return 1;
            };
            // SAFETY: `reason` is NUL-terminated and outlives the call; `h` is this window.
            unsafe { ShutdownBlockReasonCreate(h, reason.as_ptr()) };
            asked();
            return 0;
        }
        WM_ENDSESSION => {
            // SAFETY: this window.
            unsafe { ShutdownBlockReasonDestroy(h) };
        }
        WM_NCDESTROY => {
            WINDOWS.with_borrow_mut(|w| w.remove(&(h as isize)));
            // SAFETY: the subclass set by `watch`, removed before the window is gone.
            unsafe { RemoveWindowSubclass(h, Some(session_proc), SUBCLASS) };
        }
        _ => {}
    }
    // SAFETY: the next handler of this window's own message.
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use windows_sys::Win32::System::Shutdown::ShutdownBlockReasonQuery;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WS_POPUP,
    };

    /// A hidden window of the system class STATIC, owned by the test.
    fn window() -> isize {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: valid class name, no parent, menu, instance or data.
        let h = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                9,
                9,
                null,
                null,
                null,
                std::ptr::null(),
            )
        };
        assert!(!h.is_null());
        h as isize
    }
    /// The message goes to the test's window only: the session of the user is not touched.
    fn send(h: isize, msg: u32, wp: WPARAM) -> LRESULT {
        // SAFETY: a window of this thread.
        unsafe { SendMessageW(hwnd(h), msg, wp, 0) }
    }
    fn shown(h: isize) -> Option<String> {
        let mut text = [0u16; 128];
        let mut n = text.len() as u32;
        // SAFETY: `n` is the size of the buffer.
        let ok = unsafe { ShutdownBlockReasonQuery(hwnd(h), text.as_mut_ptr(), &raw mut n) } != 0;
        ok.then(|| {
            String::from_utf16_lossy(&text)
                .trim_end_matches('\0')
                .to_owned()
        })
    }

    #[test]
    fn unsaved_changes_hold_the_end_of_the_session_back_with_a_reason() {
        let h = window();
        let asked = Rc::new(Cell::new(0));
        let count = asked.clone();
        assert!(watch(h, move || count.set(count.get() + 1)));
        assert_eq!(send(h, WM_QUERYENDSESSION, 0), 1);
        assert_eq!(asked.get(), 0);

        hold(h, Some("Chưa lưu"));
        assert_eq!(shown(h), None, "only while the session wants to end");
        assert_eq!(send(h, WM_QUERYENDSESSION, 0), 0);
        assert_eq!((asked.get(), shown(h).as_deref()), (1, Some("Chưa lưu")));
        // The user stayed.
        send(h, WM_ENDSESSION, 0);
        assert_eq!(shown(h), None);

        assert_eq!(send(h, WM_QUERYENDSESSION, 0), 0);
        // Saved while Windows waits: nothing holds it any more.
        hold(h, None);
        assert_eq!(shown(h), None);
        assert_eq!(send(h, WM_QUERYENDSESSION, 0), 1);
        // SAFETY: the test's own window.
        unsafe { DestroyWindow(hwnd(h)) };
        assert!(WINDOWS.with_borrow(HashMap::is_empty));
    }
}
