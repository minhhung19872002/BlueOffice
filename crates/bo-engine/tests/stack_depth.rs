//! How much stack the hostile files take (`bo_hostile::cases`, unoptimised build): the browser
//! gives the engine 1 MiB, `hostile_files.rs` runs on 2 MiB. Every allocation looks at the
//! stack pointer; the deepest one is kept with its backtrace, so that a frame that grew or a
//! recursion has a name.
//!
//! `cargo test -p bo-engine --test stack_depth -- --nocapture` prints a line per file.

use bo_engine::sheet::ViewRequest;
use bo_engine::{Engine, SheetEngine};
use bo_hostile::{App, Case, Config};
use std::alloc::{GlobalAlloc, Layout, System};
use std::backtrace::Backtrace;
use std::cell::Cell;
use std::sync::Mutex;

/// Stack for the files: room to see how deep they go.
const STACK: usize = 64 << 20;
/// What a file may take: 2 MiB less a margin for calls that allocate nothing.
const MOST: usize = 1700 << 10;

struct Probe;

#[global_allocator]
static GLOBAL: Probe = Probe;

thread_local! {
    /// Address at the start of the measured call (0: not measured), and the deepest seen.
    static TOP: Cell<usize> = const { Cell::new(0) };
    static DEEPEST: Cell<usize> = const { Cell::new(0) };
}
static WHERE: Mutex<String> = Mutex::new(String::new());

fn here() -> usize {
    let mark = 0u8;
    std::hint::black_box(std::ptr::addr_of!(mark)) as usize
}

fn look() {
    let _ = TOP.try_with(|top| {
        let t = top.get();
        if t == 0 {
            return;
        }
        let used = t.saturating_sub(here());
        // Steps of 32 KiB: a backtrace takes milliseconds.
        if used > DEEPEST.get() + (32 << 10) {
            DEEPEST.set(used);
            top.set(0);
            if used > 512 << 10 {
                if let Ok(mut w) = WHERE.lock() {
                    *w = Backtrace::force_capture().to_string();
                }
            }
            top.set(t);
        }
    });
}

// SAFETY: every call goes to the system allocator unchanged.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        look();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        look();
        unsafe { System.dealloc(p, l) }
    }
}

fn open_doc(bytes: &[u8], name: &str) {
    let mut e = Engine::with_bundled_fonts();
    let Ok(info) = e.open(bytes, name) else {
        return;
    };
    let _ = e.page_json(0);
    let _ = e.page_json(info.page_count.saturating_sub(1));
    let _ = e.command_json(r#"{"cmd":"updateFields"}"#);
    if info.kind == "slide" {
        let _ = e.save_pptx();
    } else {
        let _ = e.save_docx();
    }
}

fn open_sheet(bytes: &[u8], name: &str) {
    let mut e = SheetEngine::with_bundled_fonts();
    if e.open(bytes, name).is_err() {
        return;
    }
    let _ = e.exec_json(r#"{"cmd":"calculate"}"#);
    let _ = e.render_json(&ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 800.0,
        height: 600.0,
    });
    let _ = e.save("xlsx", 0);
}

/// Deepest stack of `f`, and where.
fn depth(f: impl FnOnce() + Send + 'static) -> (usize, String) {
    if let Ok(mut w) = WHERE.lock() {
        w.clear();
    }
    let used = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            TOP.set(here());
            f();
            TOP.set(0);
            DEEPEST.get()
        })
        .expect("spawn")
        .join()
        .expect("no panic");
    (used, WHERE.lock().map(|w| w.clone()).unwrap_or_default())
}

#[test]
fn hostile_files_leave_room_on_the_stack() {
    let mut files: Vec<(String, usize, String)> = Vec::new();
    for case in bo_hostile::cases(&Config::default()).expect("samples") {
        let Case {
            name, app, bytes, ..
        } = case;
        let n = name.clone();
        let (used, at) = depth(move || match app {
            App::Sheet => open_sheet(&bytes, &n),
            App::Doc | App::Slide => open_doc(&bytes, &n),
        });
        println!("{:>6} KB {name}", used >> 10);
        files.push((name, used, at));
    }
    let bytes = bo_hostile::long_word_docx(1 << 20).expect("sample");
    let (used, at) = depth(move || open_doc(&bytes, "long-word.docx"));
    println!("{:>6} KB long-word.docx", used >> 10);
    files.push(("long-word.docx".into(), used, at));
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    // The deepest path of the first files, outermost call last.
    for (name, used, at) in files.iter().take(3) {
        println!("== {name}: {} KB", used >> 10);
        for l in at
            .lines()
            .filter(|l| !l.trim_start().starts_with("at "))
            .take(90)
        {
            println!("{l}");
        }
    }
    let over: Vec<String> = files
        .iter()
        .filter(|f| f.1 > MOST)
        .map(|f| format!("{}: {} KB", f.0, f.1 >> 10))
        .collect();
    assert!(over.is_empty(), "too deep: {over:?}");
}
