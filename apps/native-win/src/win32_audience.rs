//! The audience's window of BlueSlide's Presenter View: a frameless window that covers the
//! other display and never takes the focus. Without a second display there is none.
use super::{input, scale_free_place, with_handler};
use bo_ui::{Input, Key, Mods};
use std::cell::Cell;
use windows::core::{w, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, LoadCursorW, RegisterClassExW,
    ShowWindow, IDC_ARROW, SW_HIDE, SW_SHOWNOACTIVATE, WM_DISPLAYCHANGE, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

thread_local! {
    /// The audience's window and the presenter's.
    static WINDOWS: Cell<Option<(isize, isize)>> = const { Cell::new(None) };
}

/// Every display and its rectangle.
fn displays() -> Vec<(isize, RECT)> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the vector of the call below, which outlives the enumeration.
        let out = unsafe { &mut *(out.0 as *mut Vec<(isize, RECT)>) };
        if let Some(r) = display(m) {
            out.push((m.0 as isize, r));
        }
        BOOL(1)
    }
    let mut out: Vec<(isize, RECT)> = Vec::new();
    // SAFETY: the callback runs during the call only, with the vector's address.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut out as isize));
    }
    out
}

fn display(m: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is initialised with its size and outlives the call.
    unsafe { GetMonitorInfoW(m, &raw mut info) }
        .as_bool()
        .then_some(info.rcMonitor)
}

/// The display `hwnd` is on.
fn display_of(hwnd: HWND) -> HMONITOR {
    // SAFETY: plain query on a window handle.
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

/// Tell the application the window and its size.
fn report(hwnd: HWND) {
    let mut r = RECT::default();
    // SAFETY: plain query on this thread's window.
    unsafe {
        let _ = GetClientRect(hwnd, &raw mut r);
    }
    let size = (
        (r.right - r.left).max(1) as u32,
        (r.bottom - r.top).max(1) as u32,
    );
    with_handler(|h| h.audience(Some((hwnd.0 as isize, size.0, size.1))));
}

/// Open the audience's window on another display than `main`'s, or close it.
pub(super) fn show(main: HWND, on: bool) {
    let old = WINDOWS.with(|c| c.take());
    if let Some((w, _)) = old {
        with_handler(|h| h.audience(None));
        // SAFETY: the window was created by this thread.
        unsafe {
            let _ = DestroyWindow(HWND(w as *mut _));
        }
    }
    if !on {
        return;
    }
    let own = display_of(main).0 as isize;
    let Some((_, r)) = displays().into_iter().find(|(m, _)| *m != own) else {
        return;
    };
    // SAFETY: the class name is static; a second registration fails harmlessly; the window
    // belongs to this thread.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("BlueOfficeAudience"),
            ..Default::default()
        };
        let _ = RegisterClassExW(&raw const class);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("BlueOfficeAudience"),
            w!("BlueSlide"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        WINDOWS.with(|c| c.set(Some((hwnd.0 as isize, main.0 as isize))));
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        report(hwnd);
    }
}

/// Swap Presenter View and Slide Show: each window goes to the other's display.
pub(super) fn swap(main: HWND) {
    let Some((w, _)) = WINDOWS.with(Cell::get) else {
        return;
    };
    let other = HWND(w as *mut _);
    let (Some(a), Some(b)) = (display(display_of(main)), display(display_of(other))) else {
        return;
    };
    scale_free_place(main, b);
    scale_free_place(other, a);
    report(other);
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: the usual pair for this window's paint message.
            unsafe {
                let _ = BeginPaint(hwnd, &raw mut ps);
                let _ = EndPaint(hwnd, &raw const ps);
            }
            with_handler(|h| h.paint());
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // A click on the audience's screen goes on, as one on the slide does.
        WM_LBUTTONDOWN => {
            if let Some((_, main)) = WINDOWS.with(Cell::get) {
                input(
                    HWND(main as *mut _),
                    Input::Key(Key::PageDown, Mods::default()),
                );
            }
            LRESULT(0)
        }
        // The display went away: do not cover the presenter's with the slide.
        WM_DISPLAYCHANGE => {
            let cmd = if displays().len() < 2 {
                SW_HIDE
            } else {
                SW_SHOWNOACTIVATE
            };
            // SAFETY: plain operation on this thread's window.
            unsafe {
                let _ = ShowWindow(hwnd, cmd);
            }
            LRESULT(0)
        }
        // SAFETY: the default handling of the message as it came.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
