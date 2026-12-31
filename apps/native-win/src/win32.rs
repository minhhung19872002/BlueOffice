//! Win32 window, message loop and input translation (the crate's only `unsafe` code).
// The generated bindings take references for pointer parameters.
#![allow(clippy::borrow_as_ptr)]
use bo_ui::{Input, Key, Mods, NcHit, Request};
use std::cell::{Cell, RefCell};
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::Graphics::Gdi::{ValidateRect, HBRUSH};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData, COPYDATASTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime, GetTickCount};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
    ImmSetCompositionWindow, CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT, COMPOSITIONFORM,
    GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, GetKeyState, MapVirtualKeyW, ReleaseCapture, SetCapture,
    MAPVK_VSC_TO_VK_EX, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetForegroundWindow,
    GetMessageTime, GetMessageW, GetWindowThreadProcessId, LoadCursorW, MessageBoxW,
    PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TranslateMessage, CS_DBLCLKS, CW_USEDEFAULT, IDC_ARROW, IDC_CROSS,
    IDC_IBEAM, IDC_SIZENS, IDC_SIZEWE, MB_ICONERROR, MB_OK, MSG, SPI_GETWHEELSCROLLLINES,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWMAXIMIZED, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WINDOW_EX_STYLE, WM_CHAR, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_IME_COMPOSITION,
    WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE,
    WM_SYSCHAR, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsZoomed, PeekMessageW, PostMessageW, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION,
    HTCLIENT, HTCLOSE, HTLEFT, HTMAXBUTTON, HTMINBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    NCCALCSIZE_PARAMS, PM_REMOVE, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME,
    SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_CLOSE,
    WM_COPYDATA, WM_ENDSESSION, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
    WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_NULL, WM_QUERYENDSESSION, WM_QUIT, WM_RBUTTONUP,
};
use windows::Win32::UI::WindowsAndMessaging::{SetWindowTextW, IDC_HAND, IDC_SIZEALL};

/// What the window reports to the application.
pub trait Handler {
    /// The window exists: create the swap chain for `hwnd` at its client size and scale.
    fn created(&mut self, hwnd: isize, width: u32, height: u32, scale: f32) -> Result<(), String>;
    /// An input event; `age_ms` is how long it waited in the message queue.
    fn input(&mut self, input: Input, age_ms: u32);
    /// The client area changed size.
    fn resized(&mut self, width: u32, height: u32);
    /// The window moved; update rendering settings for its current monitor.
    fn moved(&mut self, hwnd: isize);
    /// The window must be redrawn.
    fn paint(&mut self);
    /// The audience's window of a slide show: its handle and client size, `None` when it is
    /// about to close.
    fn audience(&mut self, _window: Option<(isize, u32, u32)>) {}
    /// The Windows text size setting may have changed.
    fn text_scale_changed(&mut self);
    /// Caret rectangle (x, y, width, height in client pixels), for IME windows.
    fn caret(&self) -> Option<[f32; 4]>;
    /// What a client position is for the window manager (title bar parts).
    fn nc_hit(&self, x: f32, y: f32) -> NcHit;
    /// Window operations asked for by the interface since the last call.
    fn window_requests(&mut self) -> Vec<Request>;
    /// Input changed the view, or an animation runs: a frame should be drawn.
    fn wants_frame(&self) -> bool;
    /// Draw and present one frame (waits for the swap chain, so it paces to the display).
    fn frame(&mut self);
    /// Pointer shape over the client area: `0` cell cross, `1` column resize, `2` row resize,
    /// `3` arrow, `4` text, `5` hand, `6` move, `7` none; `None` keeps the window class cursor.
    fn cursor(&self) -> Option<u8> {
        None
    }
    /// The window is asked to close (title-bar button, Alt+F4): false keeps it open (the
    /// application asks first, e.g. to save changes).
    fn close_requested(&mut self) -> bool {
        true
    }
    /// The user signs out or shuts down: whether anything would be lost. Must not wait for an
    /// answer.
    fn unsaved(&mut self) -> bool {
        !self.close_requested()
    }
    /// Text may be dropped on the window from other applications (OLE drag and drop).
    fn accepts_drops(&self) -> bool {
        false
    }
    /// Something with text is dragged over client point (`x`, `y`): whether it can drop there
    /// (the application shows where).
    fn drag_over(&mut self, _x: f32, _y: f32) -> bool {
        false
    }
    /// The drag left the window or was cancelled.
    fn drag_leave(&mut self) {}
    /// Text dropped at (`x`, `y`), copied (else moved); true when it was taken.
    fn drop_data(&mut self, _x: f32, _y: f32, _copy: bool, _data: ole_drag::DropData) -> bool {
        false
    }
    /// A drag the application started ([`Request::DragText`]) ended with OLE effect `effect`
    /// (2: moved to another place, which may be another application).
    fn drag_done(&mut self, _effect: u32) {}
    /// The swap chain's frame-latency waitable object (raw handle): the loop waits on it and
    /// the message queue together before [`Handler::frame`], so input arriving meanwhile goes
    /// into that frame instead of waiting behind it.
    fn frame_waitable(&self) -> Option<isize> {
        None
    }
    /// The wait on [`Handler::frame_waitable`] succeeded: the next frame need not wait again.
    fn frame_waited(&mut self) {}
    /// Another window of the application asks something ([`WM_COPYDATA`]): the answer.
    fn message(&mut self, _kind: usize, _data: &str) -> bool {
        false
    }
    /// Window `hwnd` of this process was destroyed (BlueDoc round 18: one process shows
    /// several windows; [`current_window`] tells which one each call is for).
    fn destroyed(&mut self, _hwnd: isize) {}
    /// Another BlueDoc window scrolled by `dy` device pixels while Synchronous Scrolling
    /// links it to this one (round 18).
    fn sync_scroll(&mut self, _dy: f32) {}
}

/// The question about unsaved changes, signing out.
#[path = "win32_close.rs"]
pub mod close;

#[path = "ole_drag.rs"]
pub mod ole_drag;

/// The audience's window of a slide show (BlueSlide).
#[path = "win32_audience.rs"]
mod audience;

/// Several windows in one process, Screen Clipping (BlueDoc round 18).
#[path = "win32_multi18.rs"]
pub mod multi18;
#[allow(unused_imports)] // BlueDoc only.
pub use multi18::current_window;

thread_local! {
    static HANDLER: RefCell<Option<Box<dyn Handler>>> = RefCell::new(None);
    /// Window button pressed in the non-client area (HTMINBUTTON / HTMAXBUTTON / HTCLOSE).
    static NC_PRESSED: Cell<u32> = const { Cell::new(0) };
    /// A WM_MOUSELEAVE / WM_NCMOUSELEAVE notification is requested.
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    static HIGH_SURROGATE: Cell<u16> = const { Cell::new(0) };
    static LAST_DOUBLE: Cell<(u32, i32, i32)> = const { Cell::new((0, 0, 0)) };
    /// Shift / Ctrl flags (MK_SHIFT, MK_CONTROL) of the last mouse button / move message.
    static MOUSE_KEYS: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    /// Window placement before going full screen (slide show), while full screen.
    static FULL_SCREEN: Cell<Option<(isize, RECT, bool)>> = const { Cell::new(None) };
}

/// WM_MOUSELEAVE (WinUser.h); not exported by this module of the bindings.
const WM_MOUSELEAVE: u32 = 0x02A3;
const BLINK_TIMER: usize = 1;
/// Longest message of another window in bytes.
const LONGEST_MESSAGE: u32 = 64 << 10;
const TICK_TIMER: usize = 2;

/// Show an error and exit.
pub fn fatal(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("BlueDoc"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn with_handler<R>(f: impl FnOnce(&mut dyn Handler) -> R) -> Option<R> {
    HANDLER.with(|h| {
        // A handler re-entered from inside itself (nested message) is skipped.
        let mut h = h.try_borrow_mut().ok()?;
        h.as_mut().map(|h| f(h.as_mut()))
    })
}

fn age() -> u32 {
    // SAFETY: plain queries of the current message's time and the tick count.
    unsafe { GetTickCount().wrapping_sub(GetMessageTime() as u32) }
}

fn mods() -> Mods {
    // SAFETY: GetKeyState only reads the thread's keyboard state.
    let down = |vk: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(vk.0)) } < 0;
    Mods {
        shift: down(VK_SHIFT),
        ctrl: down(VK_CONTROL),
        alt: down(VK_MENU),
    }
}

/// Whether Esc is held down in a window of this program, also while it handles no messages: a
/// long calculation asks.
#[allow(dead_code)] // BlueSheet only (each window is its own binary)
pub(crate) fn escape_held() -> bool {
    // SAFETY: plain queries; the id is written by the call and the window only looked at.
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&raw mut process));
        process == std::process::id() && GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0
    }
}

/// Shift / Ctrl held with the last mouse message (its MK_SHIFT / MK_CONTROL flags, so they
/// hold for posted messages too).
#[allow(dead_code)] // BlueSlide only.
pub fn mouse_mods() -> Mods {
    let (shift, ctrl) = MOUSE_KEYS.with(Cell::get);
    Mods {
        shift,
        ctrl,
        // No MK_ flag for Alt: the thread's key state (Alt+drag = block selection in BlueDoc).
        alt: mods().alt,
    }
}

fn note_mouse_keys(wparam: WPARAM) {
    MOUSE_KEYS.with(|k| k.set((wparam.0 & 0x0004 != 0, wparam.0 & 0x0008 != 0)));
    // Alt used with the mouse is not an Alt press alone: its release shows no key tips.
    if mods().alt {
        ALT_ALONE.with(|a| a.set(false));
    }
}

fn scale(hwnd: HWND) -> f32 {
    // SAFETY: `hwnd` is a live window of this thread.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

/// Local time minus UTC in minutes (time zone and daylight saving now in effect).
pub fn utc_offset_minutes() -> i32 {
    // SAFETY: both calls only fill the returned structures.
    let (utc, local) = unsafe { (GetSystemTime(), GetLocalTime()) };
    // Days since 1970 of a civil date (proleptic Gregorian).
    let days = |y: i64, m: i64, d: i64| {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    };
    let minutes = |t: &windows::Win32::Foundation::SYSTEMTIME| {
        days(i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay)) * 1440
            + i64::from(t.wHour) * 60
            + i64::from(t.wMinute)
    };
    (minutes(&local) - minutes(&utc)) as i32
}

/// The Windows text size setting (Settings › Accessibility › Text size) as a factor,
/// 1.0–2.25. Desktop word processors grow their interface text by it.
pub fn text_scale_factor() -> f32 {
    let mut value: u32 = 100;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the out pointers refer to a live DWORD and its size.
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Accessibility"),
            w!("TextScaleFactor"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut size),
        )
    }
    .is_ok();
    if ok {
        (value.clamp(100, 225) as f32) / 100.0
    } else {
        1.0
    }
}

/// Whether `path` (absolute) is on a drive that stays: not a network share, a USB stick or a
/// disc.
#[allow(dead_code)] // the PDF windows only (each window is its own binary)
pub fn fixed_drive(path: &std::path::Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(p)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: `root` is a string that ends with a zero.
    let kind = unsafe { GetDriveTypeW(windows::core::PCWSTR(root.as_ptr())) };
    // DRIVE_FIXED, DRIVE_RAMDISK (fileapi.h).
    matches!(kind, 3 | 6)
}

/// Whether apps are shown dark (Settings › Personalization › Colors).
#[allow(dead_code)] // the PDF windows only (each window is its own binary)
pub fn dark_apps() -> bool {
    let mut light: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the out pointers refer to a live DWORD and its size.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}

/// Whether Windows always underlines access keys (`SPI_GETKEYBOARDCUES`).
#[allow(dead_code)] // BlueSheet only (each window is its own binary)
pub fn keyboard_cues() -> bool {
    let mut on = windows::core::BOOL(0);
    // SAFETY: the out pointer refers to a live BOOL.
    unsafe {
        let _ = SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_GETKEYBOARDCUES,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

/// Numbers and dates drawn from number formats follow the Windows region settings of the user.
#[allow(dead_code)] // not in the PDF apps (each window is its own binary)
pub fn follow_region() {
    bo_engine::set_region(&bo_engine::Region {
        language: region_value("LocaleName").unwrap_or_default(),
        decimal: region_value("sDecimal"),
        thousands: region_value("sThousand"),
        list: region_value("sList"),
        short_date: region_value("sShortDate"),
        long_date: region_value("sLongDate"),
        long_time: region_value("sTimeFormat"),
        paper: region_value("iPaperSize").and_then(|v| v.trim().parse().ok()),
    });
}

/// A value of the user's region settings (`HKCU\Control Panel\International`), such as
/// `sShortDate` (`M/d/yyyy`) or `sDecimal`.
#[allow(dead_code)] // not in the PDF apps (each window is its own binary)
pub fn region_value(name: &str) -> Option<String> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0_u16; 128];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: the value name is NUL-terminated and outlives the call; the out pointers
    // refer to a live buffer and its size in bytes.
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\International"),
            windows::core::PCWSTR(wide.as_ptr()),
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .is_ok();
    if !ok {
        return None;
    }
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.is_empty())
}

fn point(lparam: LPARAM) -> (f32, f32) {
    let v = lparam.0 as u32;
    (
        f32::from(v as u16 as i16),
        f32::from((v >> 16) as u16 as i16),
    )
}

/// The spreadsheet's extra keys (opt-in, BlueSheet only): Alt+Enter and Alt+= (sent by
/// Windows as system keys), Ctrl+; and Ctrl+Shift+; (date / time), Ctrl+` (formulas).
static SHEET_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on [`SHEET_KEYS`] for this process.
#[allow(dead_code)] // BlueSheet only.
pub fn enable_sheet_keys() {
    SHEET_KEYS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// BlueReader: Alt pressed and released alone, or F10, comes as `Key::F(10)` (ribbon key
/// tips) instead of the system menu's keyboard mode.
static RIBBON_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on [`RIBBON_KEYS`] for this process.
#[allow(dead_code)] // BlueReader only.
pub fn enable_ribbon_keys() {
    RIBBON_KEYS.store(true, std::sync::atomic::Ordering::Relaxed);
}

thread_local! {
    /// Alt went down and no other key followed yet ([`RIBBON_KEYS`]).
    static ALT_ALONE: Cell<bool> = const { Cell::new(false) };
}

/// Whether [`RIBBON_KEYS`] takes this system key message (Alt or F10 down / up); any other
/// system key ends an Alt press alone.
fn ribbon_sys_key(msg: u32, vk: u16, m: Mods) -> bool {
    if !RIBBON_KEYS.load(std::sync::atomic::Ordering::Relaxed)
        && !DOC_KEYS.load(std::sync::atomic::Ordering::Relaxed)
    {
        return false;
    }
    let ours = (vk == 0x12 || (vk == 0x79 && !m.alt && !m.ctrl && !m.shift))
        && matches!(msg, WM_SYSKEYDOWN | 0x0105);
    if !ours {
        ALT_ALONE.with(|a| a.set(false));
    }
    ours
}

/// A message [`ribbon_sys_key`] took: `true` when it becomes `Key::F(10)` (F10 down, or Alt
/// up after Alt alone).
fn ribbon_sys_key_last(msg: u32, vk: u16, m: Mods) -> bool {
    match (msg, vk) {
        (WM_SYSKEYDOWN, 0x12) => {
            ALT_ALONE.with(|a| a.set(!m.ctrl && !m.shift));
            false
        }
        (WM_SYSKEYDOWN, _) => {
            ALT_ALONE.with(|a| a.set(false));
            true
        }
        (_, 0x12) => ALT_ALONE.with(|a| a.replace(false)),
        _ => false,
    }
}

/// A system key (Alt held) that the spreadsheet handles itself.
fn sheet_sys_key(vk: u16) -> Option<Key> {
    if !SHEET_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    match vk {
        0x0D => Some(Key::Enter),
        0xBB => Some(Key::Letter('=')),
        _ => None,
    }
}

/// The presentation window's extra Ctrl keys: Ctrl+] / Ctrl+[ and Ctrl+Shift+> / < (font
/// size steps), reported as `Key::Letter(']' | '[' | '.' | ',')`.
static SLIDE_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on [`SLIDE_KEYS`] for this process.
#[allow(dead_code)] // BlueSlide only.
pub fn enable_slide_keys() {
    SLIDE_KEYS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The word processor's extra keys (BlueDoc round 8): Ctrl+[ / Ctrl+] (font size by one point),
/// Ctrl+Space (reset character formatting, its WM_CHAR space dropped) and the Alt+Shift+arrow
/// outline keys and selected Alt+Shift letter shortcuts, which come as system keys.
static DOC_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on [`DOC_KEYS`] for this process.
#[allow(dead_code)] // BlueDoc only.
pub fn enable_doc_keys() {
    DOC_KEYS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// BlueDoc system keys with implemented Alt shortcuts. Leave other combinations,
/// including Alt+F4 and Alt+Space, to Windows.
fn doc_sys_key(vk: u16, m: Mods) -> Option<Key> {
    if !DOC_KEYS.load(std::sync::atomic::Ordering::Relaxed) || !m.alt || m.ctrl {
        return None;
    }
    // Round 27: Alt+keypad 5 (NumLock off) / Alt+Shift+keypad + − 5, Alt+Insert.
    if matches!(vk, 0x0C | 0x6B | 0x6D | 0x6A | 0x2D) {
        return doc_pad_key(vk, m);
    }
    // Round 26: the reference's Alt and Alt+Shift bindings (table rows, Alt+= equation,
    // Alt+Backspace / Alt+Enter undo and repeat, field and window F-keys).
    let common = match VIRTUAL_KEY(vk) {
        VK_HOME => Some(Key::Home),
        VK_END => Some(Key::End),
        VK_PRIOR => Some(Key::PageUp),
        VK_NEXT => Some(Key::PageDown),
        VK_BACK => Some(Key::Backspace),
        _ => match vk {
            0xBB => Some(Key::Letter('+')),
            0x70 | 0x71 | 0x75 | 0x78 => Some(Key::F((vk - 0x70 + 1) as u8)),
            _ => None,
        },
    };
    if !m.shift {
        if (0x41..=0x5A).contains(&vk) {
            return Some(Key::Letter(char::from(vk as u8).to_ascii_lowercase()));
        }
        if (0x30..=0x39).contains(&vk) {
            return Some(Key::Letter(char::from(vk as u8)));
        }
        return common.or(match VIRTUAL_KEY(vk) {
            VK_RETURN => Some(Key::Enter),
            VK_UP => Some(Key::Up),
            VK_DOWN => Some(Key::Down),
            // Alt+F3 / F5 / F7 / F8 / F11 (not Alt+F4: Windows closes the window).
            _ if matches!(vk, 0x72 | 0x74 | 0x76 | 0x77 | 0x7A) => {
                Some(Key::F((vk - 0x70 + 1) as u8))
            }
            _ => None,
        });
    }
    match VIRTUAL_KEY(vk) {
        VK_LEFT => Some(Key::Left),
        VK_RIGHT => Some(Key::Right),
        VK_UP => Some(Key::Up),
        VK_DOWN => Some(Key::Down),
        // Alt+Shift letters the reference binds (A C D E F I K L M N O P R T U X).
        _ if matches!(
            vk,
            0x41 | 0x43
                | 0x44
                | 0x45
                | 0x46
                | 0x49
                | 0x4B
                | 0x4C
                | 0x4D
                | 0x4E
                | 0x4F
                | 0x50
                | 0x52
                | 0x54
                | 0x55
                | 0x58
        ) =>
        {
            Some(Key::Letter(char::from(vk as u8).to_ascii_lowercase()))
        }
        _ if (0x31..=0x39).contains(&vk) => Some(Key::Letter(char::from(vk as u8))),
        _ if vk == 0xBD => Some(Key::Letter('-')),
        _ => common,
    }
}

/// Round 27: Insert (VK_INSERT) and the keypad's + − * 5 (VK_ADD, VK_SUBTRACT, VK_MULTIPLY,
/// VK_NUMPAD5 with Ctrl, VK_CLEAR = keypad 5 with NumLock off) when a modifier makes them
/// shortcuts; Alt with NumLock on keeps the keypad digits for Alt codes (é = Alt+0233).
fn doc_pad_key(vk: u16, m: Mods) -> Option<Key> {
    let modded = m.ctrl || m.alt;
    match vk {
        0x2D => Some(Key::Insert),
        0x6B if modded => Some(Key::NumPlus),
        0x6D if modded => Some(Key::NumMinus),
        0x6A if modded => Some(Key::NumStar),
        0x0C if modded || m.shift => Some(Key::Num5),
        0x65 if m.ctrl => Some(Key::Num5),
        _ => None,
    }
}

/// Identify a translated system character by the key's scan code, not the character:
/// keyboard layouts can translate the same key to different characters (or vice versa).
fn doc_sys_char(lparam: LPARAM, m: Mods) -> bool {
    let scan = ((lparam.0 as usize >> 16) & 0xff) as u32;
    if scan == 0 {
        return false;
    }
    // SAFETY: this is a pure keyboard-layout query with a scan-code value.
    let vk = unsafe { MapVirtualKeyW(scan, MAPVK_VSC_TO_VK_EX) } as u16;
    doc_sys_key(vk, m).is_some()
}

fn key(vk: u16, m: Mods) -> Option<Key> {
    // BlueDoc round 27: Insert and the numeric keypad keys the reference binds (with Ctrl or
    // Alt; plain keypad keys still type through WM_CHAR).
    if DOC_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(k) = doc_pad_key(vk, m) {
            return Some(k);
        }
    }
    if m.ctrl && DOC_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        // VK_OEM_6 ], VK_OEM_4 [, VK_OEM_PERIOD, VK_OEM_COMMA, VK_SPACE.
        match vk {
            0xDD => return Some(Key::Letter(']')),
            0xDB => return Some(Key::Letter('[')),
            0xBE => return Some(Key::Letter('.')),
            0xBC => return Some(Key::Letter(',')),
            0x20 => return Some(Key::Letter(' ')),
            // Ctrl+Alt+Shift+/ (¿, round 26).
            0xBF => return Some(Key::Letter('/')),
            _ => {}
        }
    }
    if m.ctrl && vk == 0xBA && SHEET_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        return Some(Key::Letter(';'));
    }
    if m.ctrl && SLIDE_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        // VK_OEM_6 ], VK_OEM_4 [, VK_OEM_PERIOD, VK_OEM_COMMA.
        match vk {
            0xDD => return Some(Key::Letter(']')),
            0xDB => return Some(Key::Letter('[')),
            0xBE => return Some(Key::Letter('.')),
            0xBC => return Some(Key::Letter(',')),
            _ => {}
        }
    }
    let k = VIRTUAL_KEY(vk);
    Some(match k {
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_RETURN => Key::Enter,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        // VK_F1..VK_F12
        _ if (0x70..=0x7B).contains(&vk) => Key::F((vk - 0x70 + 1) as u8),
        // Ctrl+letter shortcuts; plain letters arrive as text (WM_CHAR).
        // Ctrl+Break (VK_CANCEL): cancel, as Esc.
        _ if m.ctrl && vk == 0x03 => Key::Escape,
        _ if m.ctrl && (0x41..=0x5A).contains(&vk) => {
            Key::Letter(char::from(vk as u8).to_ascii_lowercase())
        }
        // Ctrl + plus, minus and digits (zoom shortcuts of the reader).
        _ if m.ctrl && matches!(vk, 0xBB | 0x6B) => Key::Letter('+'),
        _ if m.ctrl && matches!(vk, 0xBD | 0x6D) => Key::Letter('-'),
        _ if m.ctrl && (0x30..=0x39).contains(&vk) => Key::Letter(char::from(vk as u8)),
        // BlueReader: Shift+Space (pages up); the space text still follows as WM_CHAR.
        _ if vk == 0x20
            && m.shift
            && !m.ctrl
            && !m.alt
            && RIBBON_KEYS.load(std::sync::atomic::Ordering::Relaxed) =>
        {
            Key::Letter(' ')
        }
        _ => return None,
    })
}

fn place_ime(hwnd: HWND) {
    let Some(Some([x, y, _, h])) = with_handler(|h| h.caret()) else {
        return;
    };
    // SAFETY: the input context belongs to `hwnd` and is released after use.
    unsafe {
        let ctx = ImmGetContext(hwnd);
        if ctx.is_invalid() {
            return;
        }
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT {
                x: x as i32,
                y: (y + h) as i32,
            },
            ..Default::default()
        };
        let _ = ImmSetCompositionWindow(ctx, &form);
        // Candidate lists open just under the caret.
        let cand = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: POINT {
                x: x as i32,
                y: (y + h) as i32,
            },
            ..Default::default()
        };
        let _ = ImmSetCandidateWindow(ctx, &cand);
        let _ = ImmReleaseContext(hwnd, ctx);
    }
}

/// The input method's composition (`GCS_COMPSTR`) or result (`GCS_RESULTSTR`) string.
fn ime_string(hwnd: HWND, which: IME_COMPOSITION_STRING) -> Option<String> {
    // SAFETY: the context belongs to `hwnd`; the buffer has the byte length the first call
    // reported and is released with the context.
    unsafe {
        let ctx = ImmGetContext(hwnd);
        if ctx.is_invalid() {
            return None;
        }
        let bytes = ImmGetCompositionStringW(ctx, which, None, 0);
        let mut out = None;
        if bytes > 0 {
            let mut buf = vec![0u16; bytes as usize / 2];
            let got =
                ImmGetCompositionStringW(ctx, which, Some(buf.as_mut_ptr().cast()), bytes as u32);
            if got > 0 {
                buf.truncate(got as usize / 2);
                out = Some(String::from_utf16_lossy(&buf));
            }
        }
        let _ = ImmReleaseContext(hwnd, ctx);
        out
    }
}

fn input(hwnd: HWND, i: Input) {
    let age = age();
    with_handler(|h| h.input(i, age));
    let requests = with_handler(|h| h.window_requests()).unwrap_or_default();
    for r in requests {
        window_request(hwnd, &r);
    }
}

fn window_request(hwnd: HWND, r: &Request) {
    // SAFETY: plain window operations on this thread's window.
    unsafe {
        match r {
            Request::Minimize => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            Request::ToggleMaximize => {
                let cmd = if IsZoomed(hwnd).as_bool() {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                let _ = ShowWindow(hwnd, cmd);
            }
            Request::Close => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            // BLUEOFFICE_NO_FULLSCREEN=1 (measurement scripts): stay in the window, which a
            // full-screen flip swap chain would leave blank in PrintWindow captures.
            Request::FullScreen(_) if std::env::var_os("BLUEOFFICE_NO_FULLSCREEN").is_some() => {}
            Request::FullScreen(on) => full_screen(hwnd, *on),
            Request::Audience(true) if std::env::var_os("BLUEOFFICE_NO_FULLSCREEN").is_some() => {}
            Request::Audience(on) => audience::show(hwnd, *on),
            Request::SwapDisplays => audience::swap(hwnd),
            Request::DragText {
                text,
                html,
                internal,
            } => {
                let effect = ole_drag::drag(text, html, internal);
                with_handler(|h| h.drag_done(effect));
            }
            _ => {}
        }
    }
}

/// Number of displays.
#[allow(dead_code)] // BlueSlide only (other bins include this file too)
pub fn display_count() -> usize {
    use windows::Win32::UI::WindowsAndMessaging::SM_CMONITORS;
    // SAFETY: plain metric query.
    usize::try_from(unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CMONITORS)
    })
    .unwrap_or(1)
}

/// Cover `r` with frameless window `hwnd`. Twice: on a display of another scale Windows sizes
/// the window anew after the first move.
fn scale_free_place(hwnd: HWND, r: RECT) {
    for _ in 0..2 {
        // SAFETY: plain operation on this thread's window.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Show or hide the mouse pointer now (the next WM_SETCURSOR keeps it so).
#[allow(dead_code)] // BlueSlide only (other bins include this file too)
pub fn set_cursor_hidden(hidden: bool) {
    // SAFETY: plain cursor calls on this thread's window.
    unsafe {
        if hidden {
            SetCursor(None);
        } else if let Ok(c) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(c));
        }
    }
}

/// Cover the window's monitor without frame (slide show), or restore the window.
fn full_screen(hwnd: HWND, on: bool) {
    use windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, GWL_STYLE, HWND_TOP, WS_POPUP,
    };
    // SAFETY: plain window operations on this thread's window; the structures are
    // initialised and outlive the calls.
    unsafe {
        match (on, FULL_SCREEN.with(Cell::get)) {
            (true, None) => {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                FULL_SCREEN.with(|c| c.set(Some((style, r, IsZoomed(hwnd).as_bool()))));
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if !GetMonitorInfoW(mon, &mut info).as_bool() {
                    return;
                }
                let m = info.rcMonitor;
                SetWindowLongPtrW(
                    hwnd,
                    GWL_STYLE,
                    (style & !(WS_OVERLAPPEDWINDOW.0 as isize)) | WS_POPUP.0 as isize,
                );
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    m.left,
                    m.top,
                    m.right - m.left,
                    m.bottom - m.top,
                    SWP_FRAMECHANGED,
                );
            }
            (false, Some((style, r, zoomed))) => {
                FULL_SCREEN.with(|c| c.set(None));
                SetWindowLongPtrW(hwnd, GWL_STYLE, style);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED | SWP_NOZORDER,
                );
                if zoomed {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            }
            _ => {}
        }
    }
}

/// BlueReader: the client area covers the whole window (no invisible resize borders, like
/// the reference reader); the resize edges are hit-tested inside it.
static FULL_CLIENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn on [`FULL_CLIENT`] for this process.
#[allow(dead_code)] // BlueReader only.
pub fn enable_full_client() {
    FULL_CLIENT.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn full_client() -> bool {
    FULL_CLIENT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Resize-frame thickness at the window's DPI (the part of the frame kept as non-client).
fn frame(hwnd: HWND) -> (i32, i32) {
    // SAFETY: plain metric queries.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (
            GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad,
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad,
        )
    }
}

fn track_leave(hwnd: HWND, nonclient: bool) {
    if TRACKING.with(Cell::get) {
        return;
    }
    let mut flags = TME_LEAVE;
    if nonclient {
        flags |= TME_NONCLIENT;
    }
    let mut t = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: flags,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: the struct is fully initialised and outlives the call.
    if unsafe { TrackMouseEvent(&mut t) }.is_ok() {
        TRACKING.with(|c| c.set(true));
    }
}

fn client_point(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let v = lparam.0 as u32;
    let mut pt = POINT {
        x: i32::from(v as u16 as i16),
        y: i32::from((v >> 16) as u16 as i16),
    };
    // SAFETY: converts a screen point of this thread's window.
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
    }
    (pt.x as f32, pt.y as f32)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    multi18::dispatch(hwnd, msg, wparam, lparam, wndproc_inner)
}

#[allow(clippy::too_many_lines)] // one arm per window message
fn wndproc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CHAR => {
            let unit = wparam.0 as u16;
            let text = match unit {
                0xD800..=0xDBFF => {
                    HIGH_SURROGATE.with(|s| s.set(unit));
                    return LRESULT(0);
                }
                0xDC00..=0xDFFF => {
                    let high = HIGH_SURROGATE.with(|s| s.replace(0));
                    String::from_utf16(&[high, unit]).ok()
                }
                // Control characters (Backspace, Enter, Ctrl+letters) come as WM_KEYDOWN.
                0..=0x1F | 0x7F => None,
                // Ctrl+Space is a shortcut of the word processor (its key-down ran it).
                0x20 if DOC_KEYS.load(std::sync::atomic::Ordering::Relaxed) && mods().ctrl => None,
                _ => String::from_utf16(&[unit]).ok(),
            };
            if let Some(text) = text {
                input(hwnd, Input::Text(text));
            }
            LRESULT(0)
        }
        WM_SYSKEYDOWN | 0x0105 if ribbon_sys_key(msg, wparam.0 as u16, mods()) => {
            if ribbon_sys_key_last(msg, wparam.0 as u16, mods()) {
                input(hwnd, Input::Key(Key::F(10), Mods::default()));
            }
            LRESULT(0)
        }
        WM_SYSKEYDOWN if doc_sys_key(wparam.0 as u16, mods()).is_some() => {
            let m = mods();
            if let Some(k) = doc_sys_key(wparam.0 as u16, m) {
                input(hwnd, Input::Key(k, m));
            }
            LRESULT(0)
        }
        // BlueReader: Alt+← / Alt+→ step through the views (previous / next view).
        WM_SYSKEYDOWN
            if RIBBON_KEYS.load(std::sync::atomic::Ordering::Relaxed)
                && matches!(wparam.0, 0x25 | 0x27) =>
        {
            let k = if wparam.0 == 0x25 {
                Key::Left
            } else {
                Key::Right
            };
            input(hwnd, Input::Key(k, mods()));
            LRESULT(0)
        }
        WM_SYSKEYDOWN if sheet_sys_key(wparam.0 as u16).is_some() => {
            if let Some(k) = sheet_sys_key(wparam.0 as u16) {
                input(hwnd, Input::Key(k, mods()));
            }
            LRESULT(0)
        }
        // TranslateMessage also queues WM_SYSCHAR for Alt shortcuts. The shortcut
        // already consumed it; do not let DefWindowProc interpret it as a menu mnemonic.
        WM_SYSCHAR if doc_sys_char(lparam, mods()) => LRESULT(0),
        WM_SYSCHAR
            if SHEET_KEYS.load(std::sync::atomic::Ordering::Relaxed)
                && matches!(wparam.0, 0x0D | 0x3D) =>
        {
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // Alt followed by a Ctrl-modified key may arrive as WM_KEYDOWN rather than
            // WM_SYSKEYDOWN. It is not an Alt press alone.
            ALT_ALONE.with(|a| a.set(false));
            let m = mods();
            match key(wparam.0 as u16, m) {
                Some(k) => {
                    input(hwnd, Input::Key(k, m));
                    LRESULT(0)
                }
                // SAFETY: default processing of this window's own message.
                None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        }
        WM_MOUSEWHEEL => {
            let delta = f32::from((wparam.0 >> 16) as u16 as i16);
            let mut lines = 3_u32;
            // SAFETY: the out pointer refers to a live u32.
            unsafe {
                let _ = SystemParametersInfoW(
                    SPI_GETWHEELSCROLLLINES,
                    0,
                    Some((&raw mut lines).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
            }
            if mods().ctrl {
                // Ctrl + wheel zooms, one 10 % step per notch.
                input(hwnd, Input::Zoom(delta / 120.0));
                return LRESULT(0);
            }
            // About one text line (20 logical px) per wheel line.
            let px = -delta / 120.0 * lines as f32 * 20.0 * scale(hwnd);
            input(hwnd, Input::Wheel(px));
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            note_mouse_keys(wparam);
            let (x, y) = point(lparam);
            // SAFETY: plain queries and capture of this thread's window.
            let (now, limit) = unsafe {
                let _ = SetCapture(hwnd);
                (GetMessageTime() as u32, GetDoubleClickTime())
            };
            let count = if msg == WM_LBUTTONDBLCLK {
                LAST_DOUBLE.with(|d| d.set((now, x as i32, y as i32)));
                2
            } else {
                // A click soon after a double click, near it, is a triple click.
                let (t, dx, dy) = LAST_DOUBLE.with(Cell::get);
                let near = (dx - x as i32).abs() < 4 && (dy - y as i32).abs() < 4;
                if t != 0 && now.wrapping_sub(t) <= limit && near {
                    3
                } else {
                    1
                }
            };
            input(
                hwnd,
                Input::Press {
                    x,
                    y,
                    count,
                    shift: mods().shift,
                },
            );
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            note_mouse_keys(wparam);
            let (x, y) = point(lparam);
            // MK_LBUTTON
            if wparam.0 & 0x0001 != 0 {
                input(hwnd, Input::Drag { x, y });
            } else {
                input(hwnd, Input::Move { x, y });
            }
            track_leave(hwnd, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            note_mouse_keys(wparam);
            // SAFETY: releases this thread's mouse capture.
            unsafe {
                let _ = ReleaseCapture();
            }
            let (x, y) = point(lparam);
            input(hwnd, Input::Release { x, y });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = point(lparam);
            input(hwnd, Input::Context { x, y });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == BLINK_TIMER => {
            with_handler(|h| h.input(Input::Blink, 0));
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TICK_TIMER => {
            with_handler(|h| h.input(Input::Tick, 0));
            LRESULT(0)
        }
        WM_MOVE => {
            with_handler(|h| h.moved(hwnd.0 as isize));
            LRESULT(0)
        }
        WM_SIZE => {
            let v = lparam.0 as u32;
            let (w, h) = (v & 0xFFFF, v >> 16);
            if w > 0 && h > 0 {
                with_handler(|hd| hd.resized(w, h));
            }
            // SIZE_MAXIMIZED = 2
            input(hwnd, Input::Maximized(wparam.0 == 2));
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            // The text size setting may have changed: lay the interface out again.
            with_handler(|h| h.text_scale_changed());
            input(hwnd, Input::Scale(scale(hwnd)));
            // SAFETY: default processing of the message this procedure received.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            // SAFETY: for WM_DPICHANGED, lparam points to the suggested window rectangle.
            unsafe {
                let r = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            input(hwnd, Input::Scale(dpi / 96.0));
            with_handler(|h| h.moved(hwnd.0 as isize));
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            // The composition is drawn inline: no default composition window.
            place_ime(hwnd);
            LRESULT(0)
        }
        WM_IME_COMPOSITION => {
            place_ime(hwnd);
            let flags = lparam.0 as u32;
            if flags & GCS_RESULTSTR.0 != 0 {
                if let Some(text) = ime_string(hwnd, GCS_RESULTSTR) {
                    input(hwnd, Input::Preedit(String::new()));
                    input(hwnd, Input::Text(text));
                }
            }
            if flags & GCS_COMPSTR.0 != 0 {
                let comp = ime_string(hwnd, GCS_COMPSTR).unwrap_or_default();
                input(hwnd, Input::Preedit(comp));
            }
            LRESULT(0)
        }
        WM_IME_ENDCOMPOSITION => {
            input(hwnd, Input::Preedit(String::new()));
            LRESULT(0)
        }
        WM_PAINT => {
            // SAFETY: validates this window's whole client area.
            unsafe {
                let _ = ValidateRect(Some(hwnd), None);
            }
            with_handler(|h| h.paint());
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // WM_SETCURSOR over the client area: the handler's pointer shape, if it has one.
        0x0020 if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            let shape = with_handler(|h| h.cursor()).flatten();
            let Some(shape) = shape else {
                // SAFETY: default processing of this window's own message.
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            };
            if shape == 7 {
                // No pointer (BlueSlide's show: Ctrl+H, or Ctrl+U after a pause).
                // SAFETY: hiding this window's own cursor.
                unsafe {
                    SetCursor(None);
                }
                return LRESULT(1);
            }
            let id = match shape {
                // IDC_PEN (MAKEINTRESOURCE(32631), WinUser.h): BlueDoc's Draw Table pencil.
                8 => PCWSTR(32631 as *const u16),
                1 => IDC_SIZEWE,
                2 => IDC_SIZENS,
                3 => IDC_ARROW,
                4 => IDC_IBEAM,
                5 => IDC_HAND,
                6 => IDC_SIZEALL,
                _ => IDC_CROSS,
            };
            // SAFETY: system cursors are shared and need no release.
            unsafe {
                if let Ok(c) = LoadCursorW(None, id) {
                    SetCursor(Some(c));
                }
            }
            LRESULT(1)
        }
        // Full screen: the client area is the whole window.
        WM_NCCALCSIZE if wparam.0 != 0 && FULL_SCREEN.with(Cell::get).is_some() => LRESULT(0),
        WM_NCCALCSIZE if wparam.0 != 0 => {
            // The client area covers the title bar (drawn by the interface); the resize frame
            // stays non-client on the left, right and bottom, and off-screen when maximised.
            let (fx, fy) = frame(hwnd);
            // SAFETY: for WM_NCCALCSIZE with wParam TRUE, lParam points to NCCALCSIZE_PARAMS.
            unsafe {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let r = &mut params.rgrc[0];
                let zoomed = IsZoomed(hwnd).as_bool();
                // FULL_CLIENT: the whole window is client unless maximised (then the frame
                // lies off-screen and stays non-client on every side).
                if !full_client() || zoomed {
                    r.left += fx;
                    r.right -= fx;
                    r.bottom -= fy;
                }
                if zoomed {
                    r.top += fy;
                }
            }
            LRESULT(0)
        }
        WM_NCHITTEST if FULL_SCREEN.with(Cell::get).is_some() => LRESULT(HTCLIENT as isize),
        WM_NCHITTEST => {
            // SAFETY: default processing of this window's own message.
            let def = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            if def.0 != HTCLIENT as isize {
                return def;
            }
            let (x, y) = client_point(hwnd, lparam);
            let (fx, fy) = frame(hwnd);
            // SAFETY: plain query of this window's state and size.
            let (zoomed, width) = unsafe {
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                (IsZoomed(hwnd).as_bool(), r.right as f32)
            };
            if full_client() && !zoomed {
                // Resize edges inside the client: 4 px at 100 % (5 at 125 %), corners twice
                // as long, so the scroll bar at the right edge stays usable.
                let dpi_k = fx as f32 / 8.0;
                let edge = (4.0 * dpi_k.max(1.0)).round();
                // SAFETY: plain query of this window's size.
                let height = unsafe {
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    r.bottom as f32
                };
                let left = x < edge;
                let right = x >= width - edge;
                let top = y < edge;
                let bottom = y >= height - edge;
                let near_left = x < 4.0 * edge;
                let near_right = x >= width - 4.0 * edge;
                let near_top = y < 4.0 * edge;
                let near_bottom = y >= height - 4.0 * edge;
                let code = if (top && near_left) || (left && near_top) {
                    Some(HTTOPLEFT)
                } else if (top && near_right) || (right && near_top) {
                    Some(HTTOPRIGHT)
                } else if (bottom && near_left) || (left && near_bottom) {
                    Some(HTBOTTOMLEFT)
                } else if (bottom && near_right) || (right && near_bottom) {
                    Some(HTBOTTOMRIGHT)
                } else if top {
                    Some(HTTOP)
                } else if bottom {
                    Some(HTBOTTOM)
                } else if left {
                    Some(HTLEFT)
                } else if right {
                    Some(HTRIGHT)
                } else {
                    None
                };
                if let Some(code) = code {
                    return LRESULT(code as isize);
                }
            }
            if !zoomed && y < fy as f32 && !full_client() {
                let code = if x < 2.0 * fx as f32 {
                    HTTOPLEFT
                } else if x > width - 2.0 * fx as f32 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                };
                return LRESULT(code as isize);
            }
            let code = match with_handler(|h| h.nc_hit(x, y)).unwrap_or(NcHit::Client) {
                NcHit::Caption => HTCAPTION,
                NcHit::Minimize => HTMINBUTTON,
                // Windows 11 shows the snap layouts flyout over HTMAXBUTTON.
                NcHit::Maximize => HTMAXBUTTON,
                NcHit::Close => HTCLOSE,
                NcHit::Client => HTCLIENT,
            };
            LRESULT(code as isize)
        }
        WM_NCMOUSEMOVE => {
            let (x, y) = client_point(hwnd, lparam);
            input(hwnd, Input::Move { x, y });
            track_leave(hwnd, true);
            // SAFETY: default processing of this window's own message.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            TRACKING.with(|c| c.set(false));
            input(hwnd, Input::Leave);
            LRESULT(0)
        }
        WM_NCLBUTTONDOWN if matches!(wparam.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
            // The interface draws these buttons: no default caption-button tracking.
            NC_PRESSED.with(|c| c.set(wparam.0 as u32));
            LRESULT(0)
        }
        WM_NCLBUTTONUP if matches!(wparam.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
            if NC_PRESSED.with(|c| c.replace(0)) == wparam.0 as u32 {
                let r = match wparam.0 as u32 {
                    HTMINBUTTON => Request::Minimize,
                    HTMAXBUTTON => Request::ToggleMaximize,
                    _ => Request::Close,
                };
                window_request(hwnd, &r);
            }
            LRESULT(0)
        }
        // A busy handler (`None`: a file dialog or a print job is open) keeps the window too.
        WM_CLOSE if with_handler(|h| h.close_requested()) != Some(true) => {
            let requests = with_handler(|h| h.window_requests()).unwrap_or_default();
            for r in requests {
                window_request(hwnd, &r);
            }
            // The handler asks for a frame (`wants_frame`) to show its question.
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            let unsaved = with_handler(|h| h.unsaved()) != Some(false);
            if unsaved && multi18::only_window() {
                // The question is there when the user comes back to the window.
                window_request(hwnd, &Request::Close);
            }
            close::query_end_session(hwnd, !unsaved)
        }
        WM_ENDSESSION => {
            close::end_session(hwnd);
            LRESULT(0)
        }
        WM_COPYDATA if lparam.0 != 0 => {
            // SAFETY: the system copied the structure and its data for this call.
            let (kind, data) = unsafe {
                let d = &*(lparam.0 as *const COPYDATASTRUCT);
                if d.lpData.is_null() || d.cbData > LONGEST_MESSAGE {
                    return LRESULT(0);
                }
                let bytes = std::slice::from_raw_parts(d.lpData.cast::<u8>(), d.cbData as usize);
                (d.dwData, String::from_utf8_lossy(bytes).into_owned())
            };
            let yes = with_handler(|h| h.message(kind, &data)) == Some(true);
            // Wakes the message loop, which draws what changed.
            // SAFETY: a message to this thread's window.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
            LRESULT(isize::from(yes))
        }
        WM_DESTROY => {
            with_handler(|h| h.destroyed(hwnd.0 as isize));
            // The last window of the process ends this thread's message loop.
            if multi18::window_closed() {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        // SAFETY: default processing of this window's own message.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Create the main window, hand it to `handler` and run the message loop until it closes.
pub fn run(title: &str, handler: Box<dyn Handler>) -> Result<(), String> {
    HANDLER.with(|h| *h.borrow_mut() = Some(handler));
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    // SAFETY: the class and title strings outlive the window; the window procedure only touches
    // thread-local state; every handle belongs to this thread.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_IBEAM).unwrap_or_default(),
            hbrBackground: HBRUSH::default(),
            lpszClassName: w!("BlueOfficeNativeDoc"),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err("RegisterClassExW failed".into());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BlueOfficeNativeDoc"),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            860,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        // BLUEOFFICE_SHOW_NOACTIVATE=1 (measurement scripts) shows the window without taking
        // the focus from the user's window.
        let quiet = std::env::var_os("BLUEOFFICE_SHOW_NOACTIVATE").is_some();
        // BLUEOFFICE_WINDOW=1500x1102 (measurement scripts) opens the window at that size at
        // (40, 40), so BLUEOFFICE_ACTIONS run at the size it is captured at.
        let place = std::env::var("BLUEOFFICE_WINDOW").ok().and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse::<i32>().ok()?, h.trim().parse::<i32>().ok()?))
        });
        let (pw, ph) = place.unwrap_or((0, 0));
        // Recompute the frame now that WM_NCCALCSIZE removes the system caption.
        let _ = SetWindowPos(
            hwnd,
            None,
            40,
            40,
            pw,
            ph,
            SWP_FRAMECHANGED
                | if place.is_some() {
                    windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0)
                } else {
                    SWP_NOMOVE | SWP_NOSIZE
                }
                | SWP_NOZORDER
                | if quiet {
                    SWP_NOACTIVATE
                } else {
                    windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0)
                },
        );
        let show = if quiet {
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE
        } else {
            SW_SHOWMAXIMIZED
        };
        let _ = ShowWindow(hwnd, show);
        if quiet {
            // The first ShowWindow of a process takes the starting process's show state (a
            // hidden script starts it minimised); the second one is ours.
            let _ = ShowWindow(hwnd, show);
        }
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let (w, h) = (
            (rect.right - rect.left).max(1) as u32,
            (rect.bottom - rect.top).max(1) as u32,
        );
        multi18::window_opened();
        if let Some(Err(e)) = with_handler(|hd| hd.created(hwnd.0 as isize, w, h, scale(hwnd))) {
            return Err(e);
        }
        with_handler(|hd| hd.paint());
        ole_drag::register_if_wanted(hwnd);
        let _ = SetTimer(Some(hwnd), BLINK_TIMER, GetCaretBlinkTimeOr530(), None);
        let _ = SetTimer(Some(hwnd), TICK_TIMER, 100, None);
        message_loop()
    }
}

/// Handle every queued message first, then draw one frame: a burst of input (an input method
/// replacing a letter, key repeat) shows only its final state, once per refresh.
fn message_loop() -> Result<(), String> {
    let mut msg = MSG::default();
    // SAFETY: plain message calls on this thread's queue.
    unsafe {
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if with_handler(|h| h.wants_frame()).unwrap_or(false) {
                // A message first: handle it (and whatever follows) before drawing.
                if wait_for_frame() {
                    with_handler(|h| h.frame());
                }
                continue;
            }
            // Idle: sleep until the next message.
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                return Ok(());
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Wait for the swap chain to take a frame or for a message, whichever comes first; false
/// when a message came first (handle it, then wait again).
fn wait_for_frame() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT,
    };
    let Some(Some(handle)) = with_handler(|h| h.frame_waitable()) else {
        return true;
    };
    // SAFETY: the handle is the live swap chain's waitable object, only waited on.
    let r = unsafe {
        MsgWaitForMultipleObjectsEx(
            Some(&[HANDLE(handle as *mut core::ffi::c_void)]),
            100,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        )
    };
    if r.0 == 1 {
        return false;
    }
    if r.0 == 0 {
        with_handler(|h| h.frame_waited());
    }
    true
}

#[allow(non_snake_case)]
fn GetCaretBlinkTimeOr530() -> u32 {
    // SAFETY: plain query of the user's caret blink setting.
    let t = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime() };
    if t == 0 || t == u32::MAX {
        530
    } else {
        t
    }
}

// ---------------------------------------------------------------- clipboard

/// CF_UNICODETEXT (WinUser.h).
const CF_UNICODETEXT: u32 = 13;
/// CF_DIB (WinUser.h).
#[allow(dead_code)] // The PDF apps.
const CF_DIB: u32 = 8;

fn format_id(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated string that outlives the call.
    unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) }
}

/// Copy `bytes` into a movable global block and hand it to the clipboard as `format`.
fn put(format: u32, bytes: &[u8]) {
    // SAFETY: the block is allocated with the needed size, written while locked, and its
    // ownership passes to the clipboard on success (freed here only on failure).
    unsafe {
        let Ok(block) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
            return;
        };
        let ptr = GlobalLock(block).cast::<u8>();
        if ptr.is_null() {
            let _ = GlobalFree(Some(block));
            return;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(block);
        if SetClipboardData(format, Some(HANDLE(block.0))).is_err() {
            let _ = GlobalFree(Some(block));
        }
    }
}

/// Read clipboard data of `format` as bytes (the block's full size).
fn get(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the handle belongs to the open clipboard; it is read only while locked and
    // within the size reported for the block.
    unsafe {
        if IsClipboardFormatAvailable(format).is_err() {
            return None;
        }
        let handle = GetClipboardData(format).ok()?;
        let block = HGLOBAL(handle.0);
        let size = GlobalSize(block);
        let ptr = GlobalLock(block).cast::<u8>();
        if ptr.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(block);
        Some(out)
    }
}

/// CF_HTML ("HTML Format") wrapper with its byte offsets.
fn cf_html(fragment: &str) -> String {
    const HEADER: &str =
        "Version:0.9\r\nStartHTML:{0}\r\nEndHTML:{1}\r\nStartFragment:{2}\r\nEndFragment:{3}\r\n";
    let pre = "<html><body><!--StartFragment-->";
    let post = "<!--EndFragment--></body></html>";
    let header_len = HEADER
        .replace("{0}", "0000000000")
        .replace("{1}", "0000000000")
        .replace("{2}", "0000000000")
        .replace("{3}", "0000000000")
        .len();
    let start_html = header_len;
    let start_frag = start_html + pre.len();
    let end_frag = start_frag + fragment.len();
    let end_html = end_frag + post.len();
    let n = |v: usize| format!("{v:010}");
    HEADER
        .replace("{0}", &n(start_html))
        .replace("{1}", &n(end_html))
        .replace("{2}", &n(start_frag))
        .replace("{3}", &n(end_frag))
        + pre
        + fragment
        + post
}

fn html_fragment(cf: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(cf);
    let field = |name: &str| -> Option<usize> {
        let at = text.find(name)? + name.len();
        text[at..].lines().next()?.trim().parse().ok()
    };
    let (start, end) = (field("StartFragment:")?, field("EndFragment:")?);
    let bytes = cf.get(start..end)?;
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// Put text, HTML and the internal form on the clipboard.
pub fn set_clipboard(text: &str, html: &str, internal: &str) {
    // SAFETY: the clipboard is opened for this thread and closed before returning.
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        put(CF_UNICODETEXT, &wide);
        if !html.is_empty() {
            let mut h = cf_html(html).into_bytes();
            h.push(0);
            put(format_id("HTML Format"), &h);
        }
        if !internal.is_empty() {
            let mut i = internal.as_bytes().to_vec();
            i.push(0);
            put(format_id("BlueOffice.Internal"), &i);
        }
        let _ = CloseClipboard();
    }
}

/// The clipboard's internal form, HTML fragment and text, as far as they are present.
#[allow(clippy::chunks_exact_to_as_chunks)] // `as_chunks` exceeds the workspace MSRV.
pub fn read_clipboard() -> (Option<String>, Option<String>, Option<String>) {
    let trim = |mut v: Vec<u8>| {
        while v.last() == Some(&0) {
            v.pop();
        }
        String::from_utf8_lossy(&v).into_owned()
    };
    // SAFETY: the clipboard is opened for this thread and closed before returning.
    unsafe {
        if OpenClipboard(None).is_err() {
            return (None, None, None);
        }
        let internal = get(format_id("BlueOffice.Internal")).map(trim);
        let html = get(format_id("HTML Format")).and_then(|b| html_fragment(&b));
        let text = get(CF_UNICODETEXT).map(|b| {
            let units: Vec<u16> = b
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|u| *u != 0)
                .collect();
            String::from_utf16_lossy(&units)
        });
        let _ = CloseClipboard();
        (internal, html, text)
    }
}

/// Whether the clipboard has a picture, and whether text, without reading it.
#[allow(dead_code)] // The PDF apps.
pub fn clipboard_has() -> (bool, bool) {
    // SAFETY: plain queries of the clipboard's formats.
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f).is_ok() };
    (has(CF_DIB), has(CF_UNICODETEXT))
}

/// Which forms the clipboard holds (internal, HTML, text), without reading it.
pub fn clipboard_kinds() -> (bool, bool, bool) {
    // SAFETY: plain queries of the clipboard's formats.
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f).is_ok() };
    (
        has(format_id("BlueOffice.Internal")),
        has(format_id("HTML Format")),
        has(CF_UNICODETEXT),
    )
}

// ---------------------------------------------------------------- file dialogs

/// The window a dialog belongs to (it takes no input while the dialog is open): the one whose
/// message is being handled, else this thread's active window.
fn dialog_owner() -> Option<HWND> {
    let h = HWND(current_window() as *mut _);
    if !h.is_invalid() {
        return Some(h);
    }
    // SAFETY: plain query of this thread's active window.
    let active = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
    (!active.is_invalid()).then_some(active)
}

/// Show the system Open (`save` false) or Save As dialog with `filters` (name, pattern such as
/// `*.docx`); the chosen path, if any.
pub fn file_dialog(save: bool, filters: &[(&str, &str)], name: &str) -> Option<std::path::PathBuf> {
    file_dialog_in(None, save, filters, name)
}

/// [`file_dialog`] starting in `folder` (the system's last folder when `None` or gone).
pub fn file_dialog_in(
    folder: Option<&std::path::Path>,
    save: bool,
    filters: &[(&str, &str)],
    name: &str,
) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
        SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let names: Vec<Vec<u16>> = filters.iter().map(|f| wide(f.0)).collect();
    let specs: Vec<Vec<u16>> = filters.iter().map(|f| wide(f.1)).collect();
    let spec: Vec<COMDLG_FILTERSPEC> = names
        .iter()
        .zip(&specs)
        .map(|(n, p)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(n.as_ptr()),
            pszSpec: PCWSTR(p.as_ptr()),
        })
        .collect();
    let file_name = wide(name);
    // SAFETY: COM is initialised for this (UI) thread; every string outlives the dialog; the
    // returned path string is freed with CoTaskMemFree after copying.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileDialog = if save {
            let d: IFileSaveDialog =
                CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        } else {
            let d: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        };
        if !spec.is_empty() {
            dialog.SetFileTypes(&spec).ok()?;
        }
        if save && !name.is_empty() {
            let _ = dialog.SetFileName(PCWSTR(file_name.as_ptr()));
            if let Some(ext) = filters.first().and_then(|f| f.1.strip_prefix("*.")) {
                let e = wide(ext);
                let _ = dialog.SetDefaultExtension(PCWSTR(e.as_ptr()));
            }
        }
        if let Some(dir) = folder {
            let dir = wide(&dir.to_string_lossy());
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(dir.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(dialog_owner()).ok()?;
        let item = dialog.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        out.map(std::path::PathBuf::from)
    }
}

/// Show the system's open dialog for several files; the chosen ones, none when cancelled.
/// The system's own window to choose a scanner and scan; the pictures land in `folder`. False
/// when there is no scanner.
#[allow(dead_code)] // BlueEditor only.
pub fn scan(hwnd: isize, folder: &std::path::Path) -> Result<bool, String> {
    use windows::core::BSTR;
    use windows::Win32::Devices::ImageAcquisition::{IWiaDevMgr2, WiaDevMgr2};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_LOCAL_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    // wiadef.h: no scanner is there, or none is on.
    const NO_DEVICE: u32 = 0x8021_0015;
    const OFFLINE: u32 = 0x8021_0005;
    let folder = BSTR::from(folder.to_string_lossy().as_ref());
    let (mut count, mut paths, mut item) = (0i32, std::ptr::null_mut::<BSTR>(), None);
    // SAFETY: plain COM on the window's own thread; the out pointers are locals that outlive the
    // call, and the array of paths is ours to free, each string and then the array.
    let r = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = CoCreateInstance::<_, IWiaDevMgr2>(&WiaDevMgr2, None, CLSCTX_LOCAL_SERVER)
            .and_then(|m| {
                m.GetImageDlg(
                    0,
                    &BSTR::new(),
                    HWND(hwnd as *mut _),
                    &folder,
                    &BSTR::from("Scan"),
                    &raw mut count,
                    &raw mut paths,
                    &raw mut item,
                )
            });
        if !paths.is_null() {
            for i in 0..usize::try_from(count).unwrap_or(0) {
                drop(std::ptr::read(paths.add(i)));
            }
            CoTaskMemFree(Some(paths.cast_const().cast()));
        }
        r
    };
    drop(item);
    match r {
        Ok(()) => Ok(true),
        Err(e) if [NO_DEVICE, OFFLINE].contains(&(e.code().0 as u32)) => Ok(false),
        Err(e) => Err(e.message()),
    }
}

#[allow(dead_code)] // BlueReader / BlueEditor only.
pub fn files_dialog(filters: &[(&str, &str)]) -> Vec<std::path::PathBuf> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM,
        SIGDN_FILESYSPATH,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let texts: Vec<(Vec<u16>, Vec<u16>)> = filters.iter().map(|f| (wide(f.0), wide(f.1))).collect();
    let spec: Vec<COMDLG_FILTERSPEC> = texts
        .iter()
        .map(|(n, p)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(n.as_ptr()),
            pszSpec: PCWSTR(p.as_ptr()),
        })
        .collect();
    let mut out = Vec::new();
    // SAFETY: COM is initialised for this (UI) thread; every string outlives the dialog; the
    // returned path strings are freed with CoTaskMemFree after copying.
    let _ = unsafe {
        (|| -> windows::core::Result<()> {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
            d.SetFileTypes(&spec)?;
            d.Show(dialog_owner())?;
            let items = d.GetResults()?;
            for i in 0..items.GetCount()? {
                let path = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                if let Ok(s) = path.to_string() {
                    out.push(std::path::PathBuf::from(s));
                }
                CoTaskMemFree(Some(path.0 as *const _));
            }
            Ok(())
        })()
    };
    out
}

/// Show the system folder picker (BlueEditor round 9: Combine Files › Add Folder); the chosen
/// folder, if any.
#[allow(dead_code)] // BlueReader / BlueEditor only.
pub fn folder_dialog() -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };
    // SAFETY: COM is initialised for this (UI) thread; the returned path string is freed with
    // CoTaskMemFree after copying.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = d.GetOptions().ok()?;
        d.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        d.Show(dialog_owner()).ok()?;
        let item = d.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        out.map(std::path::PathBuf::from)
    }
}

/// Hand a file to its default application with `verb` (`open`, `print`).
pub fn shell_open(path: &std::path::Path, verb: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain([0])
        .collect();
    let verb_w: Vec<u16> = verb.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}

/// Set the window's title (taskbar, Alt+Tab).
#[allow(dead_code)] // BlueReader only.
pub fn set_title(hwnd: isize, title: &str) {
    let text: Vec<u16> = title.encode_utf16().chain([0]).collect();
    // SAFETY: the string is NUL-terminated and outlives the call; `hwnd` is our window.
    unsafe {
        let _ = SetWindowTextW(HWND(hwnd as *mut _), PCWSTR(text.as_ptr()));
    }
}

/// Visible top-level windows whose title ends with `suffix` (BlueSlide's other windows):
/// handle and title, in z-order.
#[allow(dead_code)] // BlueSlide only.
pub fn app_windows(suffix: &str) -> Vec<(isize, String)> {
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the address of the vector below, alive during EnumWindows.
        let out = unsafe { &mut *(data.0 as *mut Vec<(isize, String)>) };
        let mut buf = [0u16; 512];
        // SAFETY: the buffer is valid for its length.
        let n = unsafe { GetWindowTextW(h, &mut buf) };
        // SAFETY: plain query on a window handle from the enumeration.
        if n > 0 && unsafe { IsWindowVisible(h) }.as_bool() {
            out.push((h.0 as isize, String::from_utf16_lossy(&buf[..n as usize])));
        }
        BOOL(1)
    }
    let mut all: Vec<(isize, String)> = Vec::new();
    // SAFETY: the callback only writes to `all`, which outlives the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(std::ptr::from_mut(&mut all) as isize));
    }
    all.retain(|(_, t)| t.ends_with(suffix));
    all
}

/// Tile (`cascade` false: side by side) or cascade windows over the primary work area.
#[allow(dead_code)] // BlueSlide only.
pub fn arrange_windows(windows: &[isize], cascade: bool) {
    use windows::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA;
    if windows.is_empty() {
        return;
    }
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(std::ptr::from_mut::<RECT>(&mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    let count = windows.len() as i32;
    for (i, &hw) in windows.iter().enumerate() {
        let i = i as i32;
        let (x, y, cx, cy) = if cascade {
            let step = 32;
            (
                area.left + i * step,
                area.top + i * step,
                aw * 3 / 4,
                ah * 3 / 4,
            )
        } else {
            (area.left + i * aw / count, area.top, aw / count, ah)
        };
        // SAFETY: plain window call on handles from `app_windows`.
        unsafe {
            let hwnd = HWND(hw as *mut _);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetWindowPos(hwnd, None, x, y, cx, cy, SWP_NOZORDER);
        }
    }
}

/// Stack windows one above the other over the primary work area, each the full width (BlueDoc
/// View › Arrange All, as the reference arranges its document windows).
#[allow(dead_code)] // BlueDoc only.
pub fn stack_windows(windows: &[isize]) {
    use windows::Win32::UI::WindowsAndMessaging::SPI_GETWORKAREA;
    if windows.is_empty() {
        return;
    }
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(std::ptr::from_mut::<RECT>(&mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    let count = windows.len() as i32;
    for (i, &hw) in windows.iter().enumerate() {
        let i = i as i32;
        // SAFETY: plain window call on handles from `app_windows`.
        unsafe {
            let hwnd = HWND(hw as *mut _);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetWindowPos(
                hwnd,
                None,
                area.left,
                area.top + i * ah / count,
                aw,
                ah / count,
                SWP_NOZORDER,
            );
        }
    }
}

/// Bring a window to the front.
#[allow(dead_code)] // BlueSlide only.
pub fn activate_window(hwnd: isize) {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    // SAFETY: plain window call.
    unsafe {
        let hwnd = HWND(hwnd as *mut _);
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        } else {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Insert › Screenshot (BlueDoc round 17): the visible top-level windows of other programs
/// that have a title and are not minimised (handle, title).
pub fn screenshot_windows(own: isize) -> Vec<(isize, String)> {
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    let mut all = app_windows("");
    all.retain(|(h, t)| {
        // SAFETY: plain query on a handle from the enumeration.
        let iconic = unsafe { IsIconic(HWND(*h as *mut _)) }.as_bool();
        *h != own && !iconic && !t.trim().is_empty() && t != "Program Manager"
    });
    all
}

/// The picture of window `h` (PrintWindow with the full content) as RGBA pixels.
pub fn capture_window(h: isize) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = HWND(h as *mut _);
    let mut r = RECT::default();
    // SAFETY: GDI objects are created, used and released within this block; the pixel
    // buffer is as large as the bitmap info says.
    unsafe {
        GetWindowRect(hwnd, &raw mut r).ok()?;
        let (w, hgt) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || hgt <= 0 || w > 16_384 || hgt > 16_384 {
            return None;
        }
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, hgt);
        let old = SelectObject(dc, bmp.into());
        // PW_RENDERFULLCONTENT (2): windows drawn by DirectComposition too.
        let ok = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -hgt,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * hgt * 4) as usize];
        let lines = GetDIBits(
            dc,
            bmp,
            0,
            hgt as u32,
            Some(px.as_mut_ptr().cast()),
            &raw mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        if !ok || lines == 0 {
            return None;
        }
        for p in px.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            p[3] = 255;
        }
        Some((w as u32, hgt as u32, px))
    }
}

/// The colour of client pixel (`x`, `y`) of our own window `h` as it is shown.
#[allow(dead_code)] // BlueEditor only (other bins include this file too)
pub fn window_colour(own: isize, x: f32, y: f32) -> Option<[u8; 3]> {
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = HWND(own as *mut _);
    let (mut frame, mut at) = (RECT::default(), POINT::default());
    // SAFETY: both calls only fill the structures passed to them.
    unsafe {
        GetWindowRect(hwnd, &raw mut frame).ok()?;
        ClientToScreen(hwnd, &raw mut at).ok().ok()?;
    }
    let (width, height, pixels) = capture_window(own)?;
    let col = u32::try_from(at.x - frame.left + x as i32).ok()?;
    let row = u32::try_from(at.y - frame.top + y as i32).ok()?;
    if col >= width || row >= height {
        return None;
    }
    let at = (row * width + col) as usize * 4;
    pixels.get(at..at + 3).map(|c| [c[0], c[1], c[2]])
}

#[cfg(test)]
mod doc_key_tests {
    use super::*;

    #[test]
    fn doc_control_punctuation_reaches_the_window() {
        enable_doc_keys();
        let mods = Mods {
            ctrl: true,
            shift: true,
            ..Mods::default()
        };
        assert_eq!(key(0xBE, mods), Some(Key::Letter('.')));
        assert_eq!(key(0xBC, mods), Some(Key::Letter(',')));
        assert_eq!(key(0xDD, mods), Some(Key::Letter(']')));
        assert_eq!(key(0xDB, mods), Some(Key::Letter('[')));
    }

    #[test]
    fn doc_system_keys_forward_only_implemented_combinations() {
        enable_doc_keys();
        let alt_shift = Mods {
            alt: true,
            shift: true,
            ctrl: false,
        };
        assert_eq!(doc_sys_key(0x44, alt_shift), Some(Key::Letter('d')));
        assert_eq!(doc_sys_key(0x58, alt_shift), Some(Key::Letter('x')));
        assert_eq!(doc_sys_key(0x25, alt_shift), Some(Key::Left));
        assert_eq!(doc_sys_key(0x73, alt_shift), None); // Alt+Shift+F4
        assert_eq!(doc_sys_key(0x20, alt_shift), None); // Alt+Space
        let alt = Mods {
            shift: false,
            ..alt_shift
        };
        assert_eq!(doc_sys_key(0x46, alt), Some(Key::Letter('f')));
        assert_eq!(doc_sys_key(0x48, alt), Some(Key::Letter('h')));
        assert_eq!(doc_sys_key(0x31, alt), Some(Key::Letter('1')));
        assert_eq!(doc_sys_key(0x73, alt), None); // Alt+F4
        assert_eq!(doc_sys_key(0x44, alt), Some(Key::Letter('d')));
        // SAFETY: the queries translate virtual keys using the current keyboard layout.
        let d_scan = unsafe {
            MapVirtualKeyW(
                0x44,
                windows::Win32::UI::Input::KeyboardAndMouse::MAPVK_VK_TO_VSC,
            )
        };
        // SAFETY: same pure keyboard-layout query for an unhandled letter (Alt+Shift+B).
        let a_scan = unsafe {
            MapVirtualKeyW(
                0x42,
                windows::Win32::UI::Input::KeyboardAndMouse::MAPVK_VK_TO_VSC,
            )
        };
        assert_ne!(d_scan, 0);
        assert!(doc_sys_char(LPARAM((d_scan as isize) << 16), alt_shift));
        assert!(!doc_sys_char(LPARAM((a_scan as isize) << 16), alt_shift));
        assert!(!doc_sys_char(LPARAM(0), alt_shift));
        assert_eq!(
            doc_sys_key(
                0x44,
                Mods {
                    ctrl: true,
                    ..alt_shift
                }
            ),
            None
        );
    }

    #[test]
    fn alt_alone_opens_keytips_but_shift_alt_does_not() {
        let plain = Mods::default();
        assert!(!ribbon_sys_key_last(WM_SYSKEYDOWN, 0x12, plain));
        assert!(ribbon_sys_key_last(0x0105, 0x12, plain));
        let shifted = Mods {
            shift: true,
            ..plain
        };
        assert!(!ribbon_sys_key_last(WM_SYSKEYDOWN, 0x12, shifted));
        assert!(!ribbon_sys_key_last(0x0105, 0x12, shifted));
        assert!(!ribbon_sys_key_last(WM_SYSKEYDOWN, 0x12, plain));
        ALT_ALONE.with(|a| a.set(false)); // Any intervening key cancels an Alt-alone press.
        assert!(!ribbon_sys_key_last(0x0105, 0x12, plain));
        enable_doc_keys();
        assert!(!ribbon_sys_key(
            WM_SYSKEYDOWN,
            0x79,
            Mods { alt: true, ..plain }
        ));
        assert!(!ribbon_sys_key(
            WM_SYSKEYDOWN,
            0x79,
            Mods {
                ctrl: true,
                ..plain
            }
        ));
        assert!(ribbon_sys_key(WM_SYSKEYDOWN, 0x79, plain));
    }
}
