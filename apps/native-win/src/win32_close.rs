//! Closing a window with unsaved changes: the question, and what Windows is told when the
//! user signs out meanwhile. A child module of `win32`.
use bo_ui::Strings;
use std::cell::RefCell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, MessageBoxW, SetDlgItemTextW, SetWindowsHookExW, UnhookWindowsHookEx,
    HCBT_ACTIVATE, IDCANCEL, IDNO, IDOK, IDYES, MB_DEFBUTTON1, MB_DEFBUTTON2, MB_ICONERROR,
    MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_YESNOCANCEL, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE,
    WH_CBT,
};

/// The answer to "save the changes?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub enum Leave {
    /// Save first; the window stays when nothing was saved.
    Save,
    /// Close and give the changes up.
    Discard,
    /// Keep the window (also Esc).
    Cancel,
}

/// Texts of the question in the interface language.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub struct Question {
    text: String,
    buttons: [String; 3],
}

#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
impl Question {
    /// The question about the file `name`.
    pub fn new(strings: &Strings, name: &str) -> Self {
        Self {
            text: format!(
                "{}\n\n{}",
                strings.fmt("unsaved.prompt", &[("name", name)]),
                strings.get("unsaved.detail")
            ),
            buttons: ["save", "dontSave", "cancel"]
                .map(|k| strings.get(&format!("unsaved.{k}")).to_owned()),
        }
    }
}

thread_local! {
    /// Button texts of the message box about to open.
    static BUTTONS: RefCell<Option<[Vec<u16>; 3]>> = const { RefCell::new(None) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn owner_of(hwnd: isize) -> Option<HWND> {
    (hwnd != 0).then_some(HWND(hwnd as *mut _))
}

/// Names the buttons of the message box when it is first shown (they are Yes / No / Cancel).
unsafe extern "system" fn name_buttons(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 {
        if let Some(texts) = BUTTONS.with(|b| b.borrow_mut().take()) {
            let dialog = HWND(wparam.0 as *mut _);
            // OK stands for the first button where there are only two; ids a box lacks do nothing.
            let texts = texts.iter().chain(&texts[..1]);
            for (id, text) in [IDYES, IDNO, IDCANCEL, IDOK].iter().zip(texts) {
                // SAFETY: the text is NUL-terminated and outlives the call; `dialog` is the
                // window being activated on this thread.
                unsafe {
                    let _ = SetDlgItemTextW(dialog, id.0, PCWSTR(text.as_ptr()));
                }
            }
        }
    }
    // SAFETY: passes the hook on with its own arguments.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Asks whether to save, over window `owner`, which takes no input meanwhile.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn ask(owner: isize, app: PCWSTR, q: &Question) -> Leave {
    // BLUEOFFICE_CLOSE=save|discard|cancel answers without the box, for scripted checks.
    match std::env::var("BLUEOFFICE_CLOSE").as_deref() {
        Ok("save") => return Leave::Save,
        Ok("discard") => return Leave::Discard,
        Ok("cancel") => return Leave::Cancel,
        _ => {}
    }
    match question(owner, app, q, MB_YESNOCANCEL | MB_DEFBUTTON1) {
        IDYES => Leave::Save,
        IDNO => Leave::Discard,
        _ => Leave::Cancel,
    }
}

/// Shows `q` as a warning with the button set `buttons`, named by its texts.
fn question(
    owner: isize,
    app: PCWSTR,
    q: &Question,
    buttons: MESSAGEBOX_STYLE,
) -> MESSAGEBOX_RESULT {
    BUTTONS.with(|b| *b.borrow_mut() = Some([0, 1, 2].map(|i| wide(&q.buttons[i]))));
    let text = wide(&q.text);
    // SAFETY: the strings are NUL-terminated and outlive the call; the hook is for this thread
    // and removed before returning.
    let answer = unsafe {
        let hook = SetWindowsHookExW(WH_CBT, Some(name_buttons), None, GetCurrentThreadId());
        let r = MessageBoxW(
            owner_of(owner),
            PCWSTR(text.as_ptr()),
            app,
            buttons | MB_ICONWARNING,
        );
        if let Ok(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        r
    };
    BUTTONS.with(|b| *b.borrow_mut() = None);
    answer
}

/// Asks whether to save a file that leaves out the things named by the text keys `lost`, in the
/// words of the texts `group`; true without asking when there are none.
#[allow(dead_code)] // BlueSheet only.
pub fn accept_losses(
    owner: isize,
    app: PCWSTR,
    strings: &Strings,
    group: &str,
    lost: &[String],
) -> bool {
    if lost.is_empty() {
        return true;
    }
    let mut text = format!("{}\n", strings.get(&format!("{group}.prompt")));
    for key in lost {
        text.push_str("\n\u{2022} ");
        text.push_str(strings.get(key));
    }
    text.push_str("\n\n");
    text.push_str(strings.get(&format!("{group}.detail")));
    let q = Question {
        text,
        buttons: ["save", "cancel", "cancel"].map(|k| strings.get(&format!("odfLost.{k}")).into()),
    };
    // A scripted check has nobody to answer.
    if let Ok(answer) = std::env::var("BLUEOFFICE_CLOSE") {
        eprintln!("{}", q.text);
        return answer != "cancel";
    }
    question(owner, app, &q, MB_OKCANCEL | MB_DEFBUTTON2) == IDOK
}

/// Tells about a file that was not saved (`error`), or saved but not as a whole.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn tell(owner: isize, app: PCWSTR, text: &str, error: bool) {
    // A scripted check has nobody to press OK.
    if std::env::var_os("BLUEOFFICE_CLOSE").is_some() {
        eprintln!("{text}");
        return;
    }
    let text = wide(text);
    let icon: MESSAGEBOX_STYLE = if error { MB_ICONERROR } else { MB_ICONWARNING };
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(owner_of(owner), PCWSTR(text.as_ptr()), app, MB_OK | icon);
    }
}

/// Writes a document, telling the user when that failed or could not be done as a whole.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn write_document(
    owner: isize,
    app: PCWSTR,
    strings: &Strings,
    path: &std::path::Path,
    bytes: Result<Vec<u8>, String>,
) -> bool {
    let name = path.display().to_string();
    let how = bytes.and_then(|b| bo_savefile::write(path, &b).map_err(|e| e.to_string()));
    match how {
        Ok(bo_savefile::Written::Whole) => true,
        Ok(bo_savefile::Written::InPlace) => {
            let text = strings.fmt("fileVariants.savedInPlace", &[("name", &name)]);
            tell(owner, app, &text, false);
            true
        }
        Err(e) => {
            let text = strings.fmt("unsaved.failed", &[("name", &name), ("error", &e)]);
            tell(owner, app, &text, true);
            false
        }
    }
}

/// The name a question calls the document by: its file, or `new` before the first save.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn document_name(file: Option<&std::path::Path>, new: &str) -> String {
    file.and_then(std::path::Path::file_name)
        .map_or_else(|| new.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Whether Save writes over `path`: only a file of the application's own format, whose
/// extensions are `own`. A `.csv` or `.doc` must not get the content of another format.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn saves_over(path: &std::path::Path, own: &[&str]) -> bool {
    path.extension()
        .is_some_and(|e| own.iter().any(|o| e.eq_ignore_ascii_case(o)))
}

/// Where Save As writes: `path`, with `ext` after it when it is not of the application's own
/// format, so that a typed `letter.doc` keeps the old document. `None`: that file is there too.
#[allow(dead_code)] // BlueDoc, BlueSheet and BlueSlide only.
pub fn own_name(path: std::path::PathBuf, own: &[&str], ext: &str) -> Option<std::path::PathBuf> {
    if saves_over(&path, own) {
        return Some(path);
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(ext);
    let path = std::path::PathBuf::from(name);
    (!path.exists()).then_some(path)
}

/// `WM_QUERYENDSESSION`: `safe` when nothing would be lost. Otherwise Windows shows the reason
/// and waits for the user.
pub(super) fn query_end_session(hwnd: HWND, safe: bool) -> LRESULT {
    if safe {
        return LRESULT(1);
    }
    // SAFETY: the reason is a static NUL-terminated string; `hwnd` belongs to this thread.
    unsafe {
        let _ = ShutdownBlockReasonCreate(hwnd, w!("Unsaved changes"));
    }
    LRESULT(0)
}

/// `WM_ENDSESSION`: the session goes on (or ends), the reason is no longer needed.
pub(super) fn end_session(hwnd: HWND) {
    // SAFETY: `hwnd` belongs to this thread.
    unsafe {
        let _ = ShutdownBlockReasonDestroy(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_question_names_the_document_in_both_languages() {
        for (locale, name) in [("en-US", "Plan.docx"), ("vi-VN", "Báo cáo.docx")] {
            let q = Question::new(&Strings::load(locale), name);
            assert!(q.text.contains(name), "{}", q.text);
            assert!(!q.text.contains("unsaved.") && !q.text.contains("{{"));
            assert!(q.buttons.iter().all(|b| !b.starts_with("unsaved.")));
        }
        let vi = Question::new(&Strings::load("vi-VN"), "x");
        assert_eq!(vi.buttons, ["&Lưu", "&Không lưu", "Hủy"]);
        assert_eq!(
            document_name(Some(Path::new("d/a.xlsx")), "Book1"),
            "a.xlsx"
        );
        assert_eq!(document_name(None, "Book1"), "Book1");
    }

    #[test]
    fn save_as_never_writes_over_another_format() {
        let own = |p: &str| own_name(p.into(), &["docx", "docm"], "docx");
        assert_eq!(own("a/letter.DOCX"), Some("a/letter.DOCX".into()));
        assert_eq!(own("a/letter.doc"), Some("a/letter.doc.docx".into()));
        assert_eq!(own("a/letter"), Some("a/letter.docx".into()));
    }

    /// An application that answers a close request with `leave`.
    struct Fake {
        leave: bool,
        asked: std::rc::Rc<std::cell::Cell<u32>>,
    }

    impl super::super::Handler for Fake {
        fn created(&mut self, _: isize, _: u32, _: u32, _: f32) -> Result<(), String> {
            Ok(())
        }
        fn input(&mut self, _: bo_ui::Input, _: u32) {}
        fn resized(&mut self, _: u32, _: u32) {}
        fn moved(&mut self, _: isize) {}
        fn paint(&mut self) {}
        fn text_scale_changed(&mut self) {}
        fn caret(&self) -> Option<[f32; 4]> {
            None
        }
        fn nc_hit(&self, _: f32, _: f32) -> bo_ui::NcHit {
            bo_ui::NcHit::Client
        }
        fn window_requests(&mut self) -> Vec<bo_ui::Request> {
            Vec::new()
        }
        fn wants_frame(&self) -> bool {
            false
        }
        fn frame(&mut self) {}
        fn close_requested(&mut self) -> bool {
            self.asked.set(self.asked.get() + 1);
            self.leave
        }
    }

    /// A window that is never shown.
    fn hidden_window() -> HWND {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        // SAFETY: a system class, static strings, no parent.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
        }
        .expect("window")
    }

    fn alive(h: HWND) -> bool {
        // SAFETY: plain query.
        unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(h)) }.as_bool()
    }

    fn send(h: HWND, msg: u32) -> isize {
        super::super::wndproc_inner(h, msg, WPARAM(1), LPARAM(0)).0
    }

    #[test]
    fn a_window_closes_only_when_its_handler_is_free_and_agrees() {
        use super::super::{with_handler, HANDLER, WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION};
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let fake = |leave| {
            let asked = asked.clone();
            HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(Fake { leave, asked })));
        };
        let hwnd = hidden_window();
        fake(true);
        // A file dialog is open: the handler is in the middle of a call.
        with_handler(|_| send(hwnd, WM_CLOSE));
        assert!(alive(hwnd), "closed under an open dialog");
        assert_eq!(with_handler(|_| send(hwnd, WM_QUERYENDSESSION)), Some(0));
        assert_eq!(asked.get(), 0);
        // Unsaved changes.
        fake(false);
        send(hwnd, WM_CLOSE);
        assert!(alive(hwnd));
        assert_eq!(asked.get(), 1);
        assert_eq!(send(hwnd, WM_QUERYENDSESSION), 0);
        send(hwnd, WM_ENDSESSION);
        // Nothing to save.
        fake(true);
        assert_eq!(send(hwnd, WM_QUERYENDSESSION), 1);
        send(hwnd, WM_CLOSE);
        assert!(!alive(hwnd));
        HANDLER.with(|h| *h.borrow_mut() = None);
    }

    #[test]
    fn save_writes_only_over_the_own_format() {
        assert!(saves_over(Path::new("a.XLSX"), &["xlsx", "xlsm"]));
        assert!(!saves_over(Path::new("a.csv"), &["xlsx", "xlsm"]));
        assert!(!saves_over(Path::new("a"), &["xlsx"]));
    }
}
