//! The application: document view, GPU page store and presentation (safe code only).
use crate::win32::close::{
    self, document_name, own_name, saves_over, write_document, Leave, Question,
};
use crate::win32::{self, Handler};
use bo_engine::{Engine, SystemFontIndex};
use bo_gpu_win::{Device, FontSpec, Frame, PageBitmap, TextRendering, WindowSurface};
use bo_render::{PageList, PathSeg, Rgba};
use bo_ui::{
    DocView, DocWindow, Font, Input, NcHit, PageStore, Painter, Request, TextMeasure, TextStyle,
};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

#[path = "doc_host6.rs"]
mod host6;
// Round 18: several windows of one document in this process, Screen Clipping.
#[path = "doc_host18.rs"]
mod host18;
// Review › Read Aloud (round 16): BlueReader's Windows speech voice module (SAPI calls
// confined to it), one voice per UI thread.
#[path = "reader_speech.rs"]
#[allow(unsafe_code)]
mod doc_speech;

thread_local! {
    static VOICE: std::cell::RefCell<doc_speech::Speech> =
        std::cell::RefCell::new(doc_speech::Speech::default());
}

/// Send Email Messages (round 16): each merged message as an unsent `.eml` draft (RFC 5322 /
/// RFC 2045 MIME, `X-Unsent: 1`) in the temporary folder, opened with the system's mail
/// program. `BLUEOFFICE_MAIL_DIR` keeps them in that folder without opening them (tests).
fn send_mails(mails: &[bo_ui::OutMail]) {
    let keep = std::env::var_os("BLUEOFFICE_MAIL_DIR").map(std::path::PathBuf::from);
    let dir = keep.clone().unwrap_or_else(std::env::temp_dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    for (i, m) in mails.iter().enumerate() {
        let path = dir.join(format!("BlueDoc-mail-{stamp}-{}.eml", i + 1));
        if std::fs::write(&path, eml(m)).is_ok() && keep.is_none() {
            let _ = win32::shell_open(&path, "open");
        }
    }
}

/// The MIME text of a message.
fn eml(m: &bo_ui::OutMail) -> String {
    use base64::Engine as _;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
    let wrap = |s: &str| {
        s.as_bytes()
            .chunks(76)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join("\r\n")
    };
    let subject = format!("=?UTF-8?B?{}?=", b64(&m.subject));
    let mut out = format!(
        "X-Unsent: 1\r\nTo: {}\r\nSubject: {subject}\r\nMIME-Version: 1.0\r\n",
        m.to
    );
    let boundary = "BlueDoc-merge-boundary";
    out += &[
        "Content-Type: multipart/mixed; boundary=\"",
        boundary,
        "\"\r\n\r\n",
    ]
    .concat();
    let (kind, body) = if m.html.is_empty() {
        ("text/plain", &m.text)
    } else {
        ("text/html", &m.html)
    };
    out += &[
        "--",
        boundary,
        "\r\nContent-Type: ",
        kind,
        "; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n",
        &wrap(&b64(body)),
        "\r\n",
    ]
    .concat();
    if let Some((name, mime, data)) = &m.attachment {
        out += &[
            "--",
            boundary,
            "\r\nContent-Type: ",
            mime,
            "; name=\"",
            name,
            "\"\r\nContent-Disposition: attachment; filename=\"",
            name,
            "\"\r\nContent-Transfer-Encoding: base64\r\n\r\n",
            &wrap(data),
            "\r\n",
        ]
        .concat();
    }
    out += &["--", boundary, "--\r\n"].concat();
    out
}

/// `BLUEOFFICE_SPEECH=0` (scripted captures): Read Aloud shows its bar but stays silent.
fn speech_muted() -> bool {
    std::env::var_os("BLUEOFFICE_SPEECH").is_some_and(|v| v == "0")
}
// Printer status (Win32 calls confined to this child module, like win32.rs).
#[path = "doc_printers6.rs"]
#[allow(unsafe_code)]
mod printers6;

/// Title of this application's message boxes.
const APP: windows::core::PCWSTR = windows::core::w!("BlueDoc");

/// Interface text size factor (the Windows text size setting), as `f32` bits.
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// Read the Windows text size setting; `BLUEOFFICE_TEXT_SCALE` (e.g. `1.1`) overrides it.
fn refresh_text_scale() {
    let factor = std::env::var("BLUEOFFICE_TEXT_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|f| (0.5..=3.0).contains(f))
        .unwrap_or_else(win32::text_scale_factor);
    TEXT_SCALE.store(factor.to_bits(), Ordering::Relaxed);
}

/// Interface text size in device pixels: the size the layout asks for, grown by the
/// Windows text size setting as a desktop word processor does. Whole pixels, halves
/// rounded down (15 px at 110 % is 16 px, 16 px is 18 px), which matched the reference.
fn ui_size(size: f32) -> f32 {
    (size * f32::from_bits(TEXT_SCALE.load(Ordering::Relaxed)) - 0.01).round()
}

/// Open the file named on the command line (or a new document) and run the window.
#[allow(clippy::too_many_lines)]
pub fn run() -> Result<(), String> {
    let mut engine = Engine::with_bundled_fonts();
    // Table gridlines for View Gridlines (drawn by the window, never printed).
    engine.set_table_grid(true);
    // DATE / TIME fields show the local time, as desktop word processors do.
    engine.set_utc_offset_minutes(win32::utc_offset_minutes());
    if std::env::var("BLUEOFFICE_SYSTEM_FONTS").as_deref() != Ok("0") {
        let cache = std::env::var_os("LOCALAPPDATA").map(|d| {
            std::path::PathBuf::from(d)
                .join("BlueOffice")
                .join("system-fonts.txt")
        });
        if let Some(dir) = cache.as_ref().and_then(|c| c.parent()) {
            let _ = std::fs::create_dir_all(dir);
        }
        engine.set_system_fonts(SystemFontIndex::scan_cached(
            &SystemFontIndex::default_dirs(),
            cache.as_deref(),
        ));
    }
    let mut file = None;
    // `--template <id>`: a new document from one of BlueOffice's templates (File › New).
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let template = (args.get(1).is_some_and(|a| a == "--template"))
        .then(|| args.get(2).map(|a| a.to_string_lossy().into_owned()))
        .flatten();
    let file_arg = if template.is_some() {
        None
    } else {
        args.get(1).cloned()
    };
    // `--print in.docx <printer> <out-file|-> [--pages 1-3] [--copies n]`: print without a
    // window (to a print-to-file printer such as the system's PDF printer when out-file is
    // given).
    if args.get(1).is_some_and(|a| a == "--print") {
        return print_tool(&args, engine);
    }
    let name = if let Some(path) = file_arg {
        {
            let path = std::path::PathBuf::from(path);
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let name = path.file_name().map_or_else(
                || "document.docx".into(),
                |n| n.to_string_lossy().into_owned(),
            );
            engine.open(&bytes, &name).map_err(|e| e.to_string())?;
            file = Some(path);
            name
        }
    } else {
        engine
            .new_document("Document1.docx")
            .map_err(|e| e.to_string())?;
        "Document1.docx".into()
    };
    // Interface language: English by default (owner's choice, 2026-11-14); BLUEOFFICE_LOCALE
    // selects another locale of packages/i18n (e.g. vi-VN).
    // File › Options › Language chooses it when the variable is not set.
    let prefs = host6::read_prefs();
    let locale = std::env::var("BLUEOFFICE_LOCALE")
        .ok()
        .or_else(|| host6::prefs_locale(&prefs))
        .unwrap_or_else(|| "en-US".into());
    bo_engine::set_interface_language(&locale);
    win32::follow_region();
    let new_document = file.is_none();
    let mut view = DocWindow::new(DocView::new(engine)?, &locale, &name);
    view.set_utc_offset_minutes(win32::utc_offset_minutes());
    // Round 6: preferences, the app's own recent list, the file shown on File › Info, the
    // printers of File › Print.
    view.set_prefs(&prefs);
    let recent = match &file {
        Some(p) => host6::touch_recent(p),
        None => host6::read_recent(),
    };
    view.set_recent(recent);
    if let Some(p) = &file {
        view.set_file_info(Some(&p.to_string_lossy()), host6::file_size(p));
        view.set_file_details(host6::file_details(p));
        // Round 21: Protected View for files from the Internet (Mark of the Web).
        view.set_download_zone(download_zone(p));
    }
    let (printers, default_printer) = host6::printers();
    // Read-only spooler state (status bits, jobs waiting) for the status line.
    view.set_printer_states(printers.iter().map(|n| printers6::state(n)).collect());
    view.set_printers(printers, default_printer);
    // A new document takes the theme, style set and effects set as the default.
    if let Some(v) = defaults_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        if new_document {
            view.apply_design_defaults(&v);
        }
        // Defaults for every document (Date and Time format).
        view.apply_interface_defaults(&v);
    }
    if let Some(t) = &template {
        view.apply_template(t);
    }
    // The user's saved building blocks (Quick Tables › Save Selection…).
    if let Some(bytes) = blocks_path().and_then(|p| std::fs::read(p).ok()) {
        use base64::Engine as _;
        view.load_block_store(&base64::engine::general_purpose::STANDARD.encode(bytes));
    }
    // The user's watermark gallery (Save Selection to Watermark Gallery…, round 17).
    if let Some(text) = watermarks_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        view.load_watermarks(&text);
    }
    // Recorded macros (View › Macros › Record Macro…, round 26).
    if let Some(text) = macros_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        view.load_macros(&text);
    }
    // Style shortcut keys (Customize Keyboard, round 17).
    if let Some(text) = keys_path().and_then(|p| std::fs::read_to_string(p).ok()) {
        view.load_key_bindings(&text);
    }
    // Sizes in the region's unit and decimal separator, as the reference shows them
    // (iMeasure 1: US system, inches). BLUEOFFICE_UNITS=cm|in overrides.
    let inches = match std::env::var("BLUEOFFICE_UNITS").as_deref() {
        Ok("in") => true,
        Ok("cm") => false,
        _ => win32::region_value("iMeasure").as_deref() == Some("1"),
    };
    let decimal = win32::region_value("sDecimal")
        .and_then(|s| s.chars().next())
        .unwrap_or('.');
    view.set_units(inches, decimal);
    let perf = std::env::var_os("BLUEOFFICE_NATIVE_PERF").and_then(|p| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    });
    let setup = host18::Setup {
        locale: locale.clone(),
        name: name.clone(),
    };
    win32::run(
        &format!("{name} — BlueDoc"),
        host18::Host::boxed(
            setup,
            Shell {
                view,
                gpu: None,
                perf,
                file,
                pending: Vec::new(),
                dirty: true,
                pending_input: None,
                last_frame: [std::time::Duration::ZERO; 3],
                clock: Instant::now(),
                hwnd: 0,
            },
        ),
    )
}

/// GPU page images, one bitmap per page index.
struct Pages {
    bitmaps: HashMap<usize, PageBitmap>,
    /// Interface pictures by id (round 18: Insert › Screenshot thumbnails).
    images: HashMap<u64, PageBitmap>,
}

struct Gpu {
    device: Device,
    surface: WindowSurface,
    pages: Pages,
}

struct Store<'a> {
    device: &'a Device,
    pages: &'a mut Pages,
}

impl PageStore for Store<'_> {
    fn update(
        &mut self,
        index: usize,
        list: &PageList,
        engine: &Engine,
        scale: f32,
        band: Option<[u32; 4]>,
    ) -> Result<(), String> {
        let (w, h) = (
            (list.width * scale).ceil() as u32,
            (list.height * scale).ceil() as u32,
        );
        let fits = self
            .pages
            .bitmaps
            .get(&index)
            .is_some_and(|b| (b.width, b.height) == (w, h));
        // A band can only be drawn over an existing image of the same size.
        let band = if fits { band } else { None };
        if !fits {
            let bitmap = self.device.create_page_bitmap(list, scale)?;
            self.pages.bitmaps.insert(index, bitmap);
        }
        let bitmap = self.pages.bitmaps.get(&index).ok_or("page bitmap")?;
        if std::env::var_os("BLUEOFFICE_NATIVE_DEBUG").is_some() {
            eprintln!("update page {index} band {band:?} new {}", !fits);
        }
        let pictures = |id: &str| {
            let bytes = engine.media_resolved(id)?;
            let (width, height, pixels) = bo_raster::decode_premultiplied(&bytes)?;
            Some(bo_gpu_win::Bitmap {
                width,
                height,
                pixels,
            })
        };
        self.device
            .draw_page(list, engine.fonts(), scale, &pictures, band, bitmap)
    }

    fn remove(&mut self, index: usize) {
        self.pages.bitmaps.remove(&index);
    }
}

struct WinPainter<'a, 'f> {
    frame: &'a Frame<'f>,
    pages: &'a HashMap<usize, PageBitmap>,
    images: &'a HashMap<u64, PageBitmap>,
}

impl Painter for WinPainter<'_, '_> {
    fn clear(&mut self, color: Rgba) {
        self.frame.clear(color);
    }
    fn gray_text(&mut self, on: bool) {
        self.frame.gray_text(on);
    }
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.frame.fill_rect(x, y, w, h, color);
    }
    fn page(&mut self, index: usize, x: i32, y: i32) {
        if let Some(bitmap) = self.pages.get(&index) {
            self.frame.draw_page(bitmap, x, y);
        }
    }
    fn text(&mut self, text: &str, x: f32, y: f32, style: TextStyle, color: Rgba) {
        self.frame
            .text(text, x, y, ui_size(style.size), style.bold, color);
    }
    fn text_font(&mut self, text: &str, x: f32, y: f32, font: &Font<'_>, color: Rgba) {
        self.frame.text_font(text, x, y, &spec(font), color);
    }
    fn path(&mut self, segs: &[PathSeg], fill: Option<Rgba>, stroke: Option<(Rgba, f32)>) {
        self.frame.path(segs, fill, stroke);
    }
    fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.frame.push_clip(x, y, w, h);
    }
    fn pop_clip(&mut self) {
        self.frame.pop_clip();
    }
    fn layer_begin(&mut self, id: usize, rect: [f32; 4], key: u64) -> bool {
        let (x, y) = (rect[0].round(), rect[1].round());
        let (r, b) = ((rect[0] + rect[2]).round(), (rect[1] + rect[3]).round());
        self.frame.layer_begin(
            id,
            [x as i32, y as i32, (r - x) as i32, (b - y) as i32],
            key,
        )
    }
    fn layer_end(&mut self, id: usize) {
        self.frame.layer_end(id);
    }
    fn image(&mut self, id: u64, dest: [f32; 4]) {
        if let Some(b) = self.images.get(&id) {
            let src = [0.0, 0.0, b.width as f32, b.height as f32];
            self.frame.draw_page_part(b, src, dest, 1.0);
        }
    }
}

/// Interface text measured by DirectWrite (before a device exists: an estimate).
struct Measure<'a>(Option<&'a Device>);

thread_local! {
    /// Interface texts whose measuring took 5 ms or more since the last input (performance log).
    static SLOW_MEASURES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl TextMeasure for Measure<'_> {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        match self.0 {
            Some(d) => {
                let t = Instant::now();
                let r = d.measure_text(text, ui_size(style.size), style.bold);
                if t.elapsed().as_millis() >= 5 {
                    SLOW_MEASURES.with(|s| {
                        s.borrow_mut()
                            .push(format!("{text:?} {:.1}ms", t.elapsed().as_secs_f64() * 1e3));
                    });
                }
                r
            }
            None => (
                text.chars().count() as f32 * style.size * 0.55,
                style.size * 1.33,
            ),
        }
    }
    fn measure_font(&self, text: &str, font: &Font<'_>) -> (f32, f32) {
        match self.0 {
            Some(d) => d.measure_font(text, &spec(font)),
            None => (
                text.chars().count() as f32 * font.size * 0.55,
                font.size * 1.33,
            ),
        }
    }
}

fn spec<'a>(f: &Font<'a>) -> FontSpec<'a> {
    FontSpec {
        family: f.family,
        size: f.size,
        weight: f.weight,
        italic: f.italic,
        underline: f.underline,
    }
}

struct Shell {
    view: DocWindow,
    gpu: Option<Gpu>,
    perf: Option<std::fs::File>,
    /// File the document was opened from (Save writes it back).
    file: Option<std::path::PathBuf>,
    /// Window operations for the window layer.
    pending: Vec<Request>,
    /// A frame is needed (drawn when the message queue is empty).
    dirty: bool,
    pending_input: Option<PendingInput>,
    /// Last frame: page preparation, interface paint, end-of-draw + present.
    last_frame: [std::time::Duration; 3],
    /// Clock of animations.
    clock: Instant,
    /// The window (driver dialogs of File › Print are owned by it).
    hwnd: isize,
}

impl Shell {
    /// Write the document to the file it came from (`.docx`); `true` when the state changed.
    fn save(&mut self) -> bool {
        // Only the own format is written over the file: another one gets a new name.
        match self.file.clone() {
            Some(path) if saves_over(&path, &["docx", "docm", "dotx", "dotm"]) => {
                self.save_to(&path)
            }
            _ => self.save_as(),
        }
    }

    fn save_to(&mut self, path: &std::path::Path) -> bool {
        let bytes = self.view.view().save_docx();
        let saved = write_document(self.hwnd, APP, self.view.strings(), path, bytes);
        if saved {
            self.view.view_mut().mark_saved();
        }
        saved
    }

    /// Save under a name picked in the dialog; the document belongs to that file from then on.
    fn save_as(&mut self) -> bool {
        let mut name = self.file.as_ref().and_then(|p| p.file_stem()).map_or_else(
            || "Document1.docx".to_owned(),
            |n| format!("{}.docx", n.to_string_lossy()),
        );
        // A new document starts in File › Options › Save's default folder.
        let folder = self.view.default_folder();
        if self.file.is_none() && !folder.is_empty() {
            name = std::path::Path::new(folder)
                .join(&name)
                .to_string_lossy()
                .into_owned();
        }
        let Some(path) = win32::file_dialog(true, &[("Word document (*.docx)", "*.docx")], &name)
        else {
            return false;
        };
        let Some(path) = own_name(path, &["docx", "docm", "dotx", "dotm"], "docx") else {
            // `letter.doc.docx` is there too: another name.
            return self.save_as();
        };
        if !self.save_to(&path) {
            return false;
        }
        let shown = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.view.set_name(&shown);
        self.view.set_recent(host6::touch_recent(&path));
        self.view
            .set_file_info(Some(&path.to_string_lossy()), host6::file_size(&path));
        self.file = Some(path);
        true
    }

    /// File › Export › Change File Type: save a copy as `ext` under a picked name.
    fn save_as_type(&mut self, ext: &str) -> bool {
        let stem = self.file.as_ref().and_then(|p| p.file_stem()).map_or_else(
            || "Document1".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let name = format!("{stem}.{ext}");
        let Some(path) = win32::file_dialog(true, &[host6::filter_of(ext)], &name) else {
            return false;
        };
        if ext == "pdf" {
            // Fields refresh as on the reference's PDF export.
            self.view.view_mut().update_print_fields();
        }
        match host6::export_as(self.view.view_mut().engine_for_export(), ext) {
            Ok(bytes) => {
                if let Err(e) = bo_savefile::write(&path, &bytes) {
                    eprintln!("export {}: {e}", path.display());
                }
            }
            Err(e) => eprintln!("export: {e}"),
        }
        false
    }

    /// File › Print: the job with the File screen's settings, on the chosen printer.
    fn print_job(&mut self, job: &bo_ui::PrintJob) {
        let title = self.file.as_ref().and_then(|p| p.file_name()).map_or_else(
            || "Document1".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        // A print refreshes SEQ, REF, PAGEREF … first (not tables of contents).
        self.view.view_mut().update_print_fields();
        let sizes = self.view.view().page_sizes_pt();
        if let Err(e) = host6::print_document(self.view.view().engine(), &sizes, job, &title, None)
        {
            eprintln!("print: {e}");
        }
    }

    /// Let the user pick a picture file and insert it at the selection.
    fn pick_picture(&mut self) -> bool {
        let filters = [(
            "Pictures (*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff;*.svg)",
            "*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff;*.svg",
        )];
        // BLUEOFFICE_PICTURE (a path) skips the dialog, for scripted comparisons.
        let path = std::env::var_os("BLUEOFFICE_PICTURE")
            .map(std::path::PathBuf::from)
            .or_else(|| win32::file_dialog(false, &filters, ""));
        let Some(path) = path else {
            return false;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return false;
        };
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.view.insert_picture(bytes, &name)
    }

    /// Requests of BlueDoc round 3: Compare's file, Envelopes and Labels' new window,
    /// Design › Set as Default; `true` to redraw.
    fn round3_request(&mut self, r: &Request) -> bool {
        let mut redraw = false;
        match r {
            // Review › Compare: the document to compare with (BLUEOFFICE_COMPARE, a
            // path, skips the dialog for scripted comparisons).
            Request::PickCompareFile => {
                let filters = [("Documents (*.docx;*.doc;*.odt)", "*.docx;*.doc;*.odt")];
                let path = std::env::var_os("BLUEOFFICE_COMPARE")
                    .map(std::path::PathBuf::from)
                    .or_else(|| win32::file_dialog(false, &filters, ""));
                if let Some(bytes) = path.as_ref().and_then(|p| std::fs::read(p).ok()) {
                    use base64::Engine as _;
                    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                    let name = path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    redraw |= self.view.compare_file(&name, &b64);
                }
            }
            // Envelopes and Labels: the new document opens in a window of its own.
            Request::OpenNewDocument => {
                if let Some(bytes) = self.view.take_new_document() {
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis());
                    let path = std::env::temp_dir().join(format!("BlueDoc-{stamp}.docx"));
                    let actions = self.view.take_new_document_actions();
                    if std::fs::write(&path, bytes).is_ok() {
                        spawn_self_with(Some(&path), actions.as_deref());
                    }
                }
            }
            // Design › Set as Default: kept for new documents.
            // Round 12: the user's building blocks file (Quick Tables › Save Selection…).
            Request::SaveBlockStore(b64) => {
                use base64::Engine as _;
                if let (Some(path), Ok(bytes)) = (
                    blocks_path(),
                    base64::engine::general_purpose::STANDARD.decode(b64),
                ) {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let _ = std::fs::write(path, bytes);
                }
            }
            Request::SaveDefaults => {
                if let (Some(path), Some(v)) = (defaults_path(), self.view.design_defaults()) {
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    // Keys set in an earlier session (theme, date format) stay.
                    let mut all: serde_json::Value = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|old| serde_json::from_str(&old).ok())
                        .filter(serde_json::Value::is_object)
                        .unwrap_or_else(|| serde_json::json!({}));
                    if let (Some(o), Ok(serde_json::Value::Object(new))) = (
                        all.as_object_mut(),
                        serde_json::from_str::<serde_json::Value>(&v),
                    ) {
                        o.extend(new);
                    }
                    let _ = std::fs::write(&path, all.to_string());
                }
            }
            _ => {}
        }
        redraw
    }

    /// Carry out the interface's requests (files, clipboard, printing); `true` to redraw.
    #[allow(clippy::too_many_lines)]
    fn handle_requests(&mut self) -> bool {
        let mut redraw = false;
        for r in self.view.take_requests() {
            match r {
                Request::Save => redraw |= self.save(),
                Request::SetClipboard {
                    text,
                    html,
                    internal,
                } => win32::set_clipboard(&text, &html, &internal),
                Request::Paste => {
                    let (internal, html, text) = win32::read_clipboard();
                    redraw |= self.view.paste(internal, html, text);
                }
                Request::New => spawn_self(None),
                Request::OpenPath(p) => spawn_self(Some(std::path::Path::new(&p))),
                Request::NewFromTemplate(id) => {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe)
                            .arg("--template")
                            .arg(id)
                            .spawn();
                    }
                }
                Request::SaveAsType(ext) => redraw |= self.save_as_type(&ext),
                Request::OpenLocation(p) => host6::open_location(&p),
                Request::OpenUrl(u) => {
                    let _ = win32::shell_open(std::path::Path::new(&u), "open");
                }
                Request::PrinterProperties(name) => {
                    // The driver's own settings dialog; nothing is printed.
                    let _ = host6::print::properties(self.hwnd, &name, None);
                }
                Request::Email { subject, body } => host6::email(&subject, &body),
                Request::Speak { text, rate } => {
                    if !speech_muted() {
                        VOICE.with(|v| {
                            if let Err(e) = v.borrow_mut().speak(&text, rate) {
                                eprintln!("speech: {e}");
                            }
                        });
                    }
                }
                Request::SpeechControl(what) => VOICE.with(|v| v.borrow_mut().control(what)),
                // Round 17: Read Aloud › Settings lists the system's voices.
                Request::ListVoices => {
                    let (list, current) = VOICE.with(|v| v.borrow_mut().voices());
                    self.view.set_voices(list, current);
                }
                Request::SetVoice(i) => VOICE.with(|v| v.borrow_mut().set_voice(i)),
                Request::SendMails(mails) => send_mails(&mails),
                Request::PrintJob(job) => self.print_job(&job),
                // Round 21: Options › Import/Export ▾ › Export all customizations.
                Request::SaveText { name, filter, text } => {
                    let filters: &[(&str, &str)] = match filter.as_str() {
                        "customization" => &[
                            ("BlueOffice customizations (*.bocustom)", "*.bocustom"),
                            ("All files (*.*)", "*.*"),
                        ],
                        _ => &[("All files (*.*)", "*.*")],
                    };
                    // BLUEOFFICE_SAVE_TEXT (a path) skips the dialog, for scripted checks.
                    let path = std::env::var_os("BLUEOFFICE_SAVE_TEXT")
                        .map(std::path::PathBuf::from)
                        .or_else(|| win32::file_dialog(true, filters, &name));
                    if let Some(p) = path {
                        if let Err(e) = bo_savefile::write(&p, text.as_bytes()) {
                            eprintln!("export: {e}");
                        }
                    }
                }
                // Round 28: Save as Picture… of the context menu.
                Request::SaveBytes { name, filter, data } => {
                    let filters: &[(&str, &str)] = match filter.as_str() {
                        "picture" => &[
                            (
                                "Pictures (*.png;*.jpg;*.gif;*.bmp)",
                                "*.png;*.jpg;*.jpeg;*.gif;*.bmp",
                            ),
                            ("All files (*.*)", "*.*"),
                        ],
                        _ => &[("All files (*.*)", "*.*")],
                    };
                    // BLUEOFFICE_SAVE_TEXT (a path) skips the dialog, for scripted checks.
                    let path = std::env::var_os("BLUEOFFICE_SAVE_TEXT")
                        .map(std::path::PathBuf::from)
                        .or_else(|| win32::file_dialog(true, filters, &name));
                    if let Some(p) = path {
                        if let Err(e) = bo_savefile::write(&p, &data) {
                            eprintln!("save picture: {e}");
                        }
                    }
                }
                Request::SavePrefs => {
                    if let Some(text) = self.view.take_prefs() {
                        host6::write_prefs(&text);
                    }
                }
                Request::Open => {
                    let filters = [
                        (
                            "Documents (*.docx;*.doc;*.odt;*.rtf;*.dotx;*.docm)",
                            "*.docx;*.doc;*.odt;*.rtf;*.dotx;*.docm",
                        ),
                        ("All files", "*.*"),
                    ];
                    if let Some(path) = win32::file_dialog(false, &filters, "") {
                        spawn_self(Some(&path));
                    }
                }
                Request::SaveAs => redraw |= self.save_as(),
                Request::ExportPdf => {
                    let name = self.file.as_ref().and_then(|p| p.file_stem()).map_or_else(
                        || "Document1.pdf".to_owned(),
                        |n| format!("{}.pdf", n.to_string_lossy()),
                    );
                    if let Some(path) = win32::file_dialog(true, &[("PDF (*.pdf)", "*.pdf")], &name)
                    {
                        // Fields refresh as on the reference's PDF export.
                        self.view.view_mut().update_print_fields();
                        match self.view.view().export_pdf() {
                            Ok(bytes) => {
                                if let Err(e) = bo_savefile::write(&path, &bytes) {
                                    eprintln!("export {}: {e}", path.display());
                                }
                            }
                            Err(e) => eprintln!("export: {e}"),
                        }
                    }
                }
                Request::Print => {
                    // Printed through the PDF application's print verb (opened when it has none).
                    self.view.view_mut().update_print_fields();
                    if let Ok(bytes) = self.view.view().export_pdf() {
                        let path = std::env::temp_dir()
                            .join(format!("bluedoc-print-{}.pdf", std::process::id()));
                        if std::fs::write(&path, bytes).is_ok()
                            && !win32::shell_open(&path, "print")
                        {
                            win32::shell_open(&path, "open");
                        }
                    }
                }
                Request::PickMergeData => {
                    let filters = [("Recipient lists (*.csv;*.xlsx)", "*.csv;*.xlsx")];
                    if let Some(path) = win32::file_dialog(false, &filters, "") {
                        if let Ok(bytes) = std::fs::read(&path) {
                            use base64::Engine as _;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                            let name = path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            redraw |= self.view.merge_data(&name, &b64);
                        }
                    }
                }
                Request::PickPicture => redraw |= self.pick_picture(),
                // Design › Themes › Browse for Themes… (round 15).
                Request::PickThemeFile => {
                    let filters = [(
                        "Themes and documents (*.thmx;*.docx;*.xlsx;*.pptx)",
                        "*.thmx;*.docx;*.xlsx;*.pptx",
                    )];
                    if let Some(bytes) =
                        win32::file_dialog(false, &filters, "").and_then(|p| std::fs::read(p).ok())
                    {
                        use base64::Engine as _;
                        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                        redraw |= self.view.apply_theme_file(&b64);
                    }
                }
                // Round 17: Text from File, Object › Create from File, picture watermark.
                Request::PickFile { purpose, filter } => {
                    let filters: &[(&str, &str)] = match filter.as_str() {
                        "documents" => &[(
                            "Documents (*.docx;*.docm;*.dotx;*.doc;*.odt;*.rtf;*.txt;*.htm;*.html)",
                            "*.docx;*.docm;*.dotx;*.doc;*.odt;*.rtf;*.txt;*.htm;*.html",
                        )],
                        "workbooks" => {
                            &[("Workbooks (*.xlsx;*.xlsm;*.xls)", "*.xlsx;*.xlsm;*.xls")]
                        }
                        "pictures" => &[(
                            "Pictures (*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff)",
                            "*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.tif;*.tiff",
                        )],
                        "models" => &[("3D Models (*.glb;*.gltf)", "*.glb;*.gltf")],
                        // Round 22: Change Icon › Browse… (icon resources are only read).
                        "icons" => &[
                            ("Icons (*.ico;*.exe;*.dll;*.png)", "*.ico;*.exe;*.dll;*.png"),
                            ("All files (*.*)", "*.*"),
                        ],
                        // Round 21: BlueOffice's own customisation files.
                        "customization" => &[
                            ("BlueOffice customizations (*.bocustom)", "*.bocustom"),
                            ("All files (*.*)", "*.*"),
                        ],
                        _ => &[("All files (*.*)", "*.*")],
                    };
                    // BLUEOFFICE_PICK (a path) skips the dialog, for scripted comparisons.
                    let path = std::env::var_os("BLUEOFFICE_PICK")
                        .map(std::path::PathBuf::from)
                        .or_else(|| win32::file_dialog(false, filters, ""));
                    if let Some(p) = path {
                        if let Ok(bytes) = std::fs::read(&p) {
                            redraw |= self
                                .view
                                .file_picked(&purpose, &p.to_string_lossy(), &bytes);
                        }
                    }
                }
                w @ (Request::ListWindows | Request::CountWindows) => {
                    let wins = win32::app_windows(" \u{2014} BlueDoc");
                    if w == Request::ListWindows {
                        let list = wins
                            .into_iter()
                            .map(|(h, t)| {
                                let title = t.trim_end_matches(" \u{2014} BlueDoc").to_owned();
                                (h, title, h == self.hwnd)
                            })
                            .collect();
                        redraw |= self.view.show_windows(list);
                    } else {
                        self.view.set_window_count(wins.len());
                        redraw = true;
                    }
                }
                Request::ActivateWindow(h) => win32::activate_window(h),
                // Round 26: Ctrl+F6 / Ctrl+Shift+F6 go round the BlueDoc windows in a fixed
                // order (window handles), as the reference's NextWindow / PrevWindow.
                Request::SaveMacros(text) => {
                    if let Some(path) = macros_path() {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, text);
                    }
                }
                Request::CycleWindow(next) => {
                    let mut wins: Vec<isize> = win32::app_windows(" \u{2014} BlueDoc")
                        .into_iter()
                        .map(|(h, _)| h)
                        .collect();
                    wins.sort_unstable();
                    if let Some(i) = wins.iter().position(|h| *h == self.hwnd) {
                        let n = wins.len();
                        let j = if next { (i + 1) % n } else { (i + n - 1) % n };
                        if j != i {
                            win32::activate_window(wins[j]);
                        }
                    }
                }
                // Insert › Screenshot: the other programs' windows, then the chosen one.
                Request::ListScreenshotWindows => redraw |= self.screenshot_gallery(),
                Request::CaptureWindow(h) => {
                    if let Some(png) = win32::capture_window(h).and_then(|(w, hh, px)| {
                        bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
                            width: w,
                            height: hh,
                            pixels: px,
                        })
                    }) {
                        redraw |= self.view.insert_picture(png, "Screenshot.png");
                    }
                }
                Request::SaveKeys(json) => {
                    if let Some(path) = keys_path() {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, json);
                    }
                }
                Request::SaveWatermarks(json) => {
                    if let Some(path) = watermarks_path() {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = std::fs::write(path, json);
                    }
                }
                Request::SideBySide => {
                    // This window on the left, the next BlueDoc window on the right.
                    let wins = win32::app_windows(" \u{2014} BlueDoc");
                    if let Some(other) = wins.iter().map(|w| w.0).find(|h| *h != self.hwnd) {
                        win32::arrange_windows(&[self.hwnd, other], false);
                    }
                }
                Request::ArrangeAll => {
                    // Every BlueDoc window (one process each), stacked like the reference.
                    let wins: Vec<isize> = win32::app_windows(" \u{2014} BlueDoc")
                        .into_iter()
                        .map(|(h, _)| h)
                        .collect();
                    win32::stack_windows(&wins);
                }
                r @ (Request::PickCompareFile
                | Request::OpenNewDocument
                | Request::SaveDefaults
                | Request::SaveBlockStore(_)) => redraw |= self.round3_request(&r),
                other => self.pending.push(other),
            }
        }
        redraw
    }

    fn render(&mut self) -> Result<(), String> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(());
        };
        let t0 = Instant::now();
        self.view.prepare(&mut Store {
            device: &gpu.device,
            pages: &mut gpu.pages,
        })?;
        let t1 = Instant::now();
        let (view, pages, images) = (&self.view, &gpu.pages.bitmaps, &gpu.pages.images);
        let mut painted = std::time::Duration::ZERO;
        let r = gpu.surface.frame(&gpu.device, |frame| {
            let p0 = Instant::now();
            view.paint(&mut WinPainter {
                frame,
                pages,
                images,
            });
            painted = p0.elapsed();
        });
        // Performance log: page re-render, interface paint, the rest of the frame (end of
        // drawing and present).
        self.last_frame = [t1 - t0, painted, t1.elapsed().saturating_sub(painted)];
        r
    }
}

/// Where Design › Set as Default keeps the defaults of new documents.
/// The user's building blocks file (round 12); `BLUEOFFICE_BLOCKS` names another one.
/// The macros BlueDoc recorded (round 26); `BLUEOFFICE_MACROS` names another file.
fn macros_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("BLUEOFFICE_MACROS") {
        return Some(std::path::PathBuf::from(p));
    }
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("bluedoc-macros.json")
    })
}

/// BlueOffice's own style shortcut keys file (round 17).
fn keys_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("bluedoc-keys.json")
    })
}

/// BlueOffice's own watermark gallery file (round 17).
fn watermarks_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("BLUEOFFICE_WATERMARKS") {
        return Some(std::path::PathBuf::from(p));
    }
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("bluedoc-watermarks.json")
    })
}

fn blocks_path() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("BLUEOFFICE_BLOCKS") {
        return Some(std::path::PathBuf::from(p));
    }
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("bluedoc-blocks.dotx")
    })
}

fn defaults_path() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("bluedoc-defaults.json")
    })
}

/// Start another BlueDoc window (with `file`, or a new document).
/// `--print in.docx <printer> <out-file|-> [--pages 1-3,5] [--copies n] [--nup n]`.
fn print_tool(args: &[std::ffi::OsString], mut engine: Engine) -> Result<(), String> {
    let arg = |i: usize| args.get(i).map(|a| a.to_string_lossy().into_owned());
    let input = arg(2).ok_or("missing input file")?;
    let printer = arg(3).ok_or("missing printer name")?;
    let out = arg(4).ok_or("missing output file (or -)")?;
    let bytes = std::fs::read(&input).map_err(|e| format!("{input}: {e}"))?;
    let name = std::path::Path::new(&input).file_name().map_or_else(
        || "document.docx".into(),
        |n| n.to_string_lossy().into_owned(),
    );
    engine.open(&bytes, &name).map_err(|e| e.to_string())?;
    let mut view = DocView::new(engine)?;
    view.update_print_fields();
    let sizes = view.page_sizes_pt();
    let mut job = bo_ui::PrintJob {
        printer,
        copies: 1,
        pages: (0..sizes.len()).collect(),
        collate: true,
        duplex: 0,
        per_sheet: 1,
    };
    let mut i = 5;
    while let Some(a) = arg(i) {
        let v = arg(i + 1).unwrap_or_default();
        match a.as_str() {
            "--pages" => {
                job.pages = v
                    .split(',')
                    .flat_map(|r| {
                        let (a, b) = r.split_once('-').unwrap_or((r, r));
                        let a = a.trim().parse::<usize>().unwrap_or(1).max(1);
                        let b = b.trim().parse::<usize>().unwrap_or(a).max(a);
                        (a - 1)..b
                    })
                    .collect();
            }
            "--copies" => job.copies = v.parse().unwrap_or(1),
            "--nup" => job.per_sheet = v.parse().unwrap_or(1),
            _ => {}
        }
        i += 2;
    }
    let output = (out != "-").then_some(out);
    let n = host6::print_document(view.engine(), &sizes, &job, &name, output)?;
    println!("printed {n} sheet(s)");
    Ok(())
}

/// [`spawn_self`] with interface commands the new window runs first (`BLUEOFFICE_ACTIONS`,
/// e.g. Print Documents of a mail merge opens the Print page there).
fn spawn_self_with(file: Option<&std::path::Path>, actions: Option<&str>) {
    let Some(actions) = actions else {
        spawn_self(file);
        return;
    };
    if let Ok(exe) = std::env::current_exe() {
        let mut cmd = std::process::Command::new(exe);
        if let Some(f) = file {
            cmd.arg(f);
        }
        cmd.env("BLUEOFFICE_ACTIONS", actions);
        let _ = cmd.spawn();
    }
}

fn spawn_self(file: Option<&std::path::Path>) {
    if let Ok(exe) = std::env::current_exe() {
        let mut cmd = std::process::Command::new(exe);
        if let Some(f) = file {
            cmd.arg(f);
        }
        let _ = cmd.spawn();
    }
}

/// Inputs handled since the last frame, for the performance log.
struct PendingInput {
    first: Instant,
    kind: &'static str,
    age_ms: u32,
    handle: std::time::Duration,
    count: u32,
}

impl Handler for Shell {
    fn created(&mut self, hwnd: isize, width: u32, height: u32, scale: f32) -> Result<(), String> {
        self.hwnd = hwnd;
        refresh_text_scale();
        let device = Device::new()?;
        if let Err(e) = device.update_window_monitor(hwnd) {
            eprintln!("monitor text settings: {e}");
        }
        // BLUEOFFICE_TEXT=system|light|gray compares text rendering without a rebuild.
        device.set_text_rendering(match std::env::var("BLUEOFFICE_TEXT").as_deref() {
            Ok("system") => TextRendering::System,
            Ok("light") => TextRendering::light_cleartype(),
            _ => TextRendering::document_default(),
        });
        let surface = WindowSurface::new(&device, hwnd, width, height)?;
        self.gpu = Some(Gpu {
            device,
            surface,
            pages: Pages {
                bitmaps: HashMap::new(),
                images: HashMap::new(),
            },
        });
        self.view.set_ole_drag(true);
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.view.handle(Input::Scale(scale), &m);
        self.view.handle(
            Input::Resize {
                width: width as f32,
                height: height as f32,
            },
            &m,
        );
        // BLUEOFFICE_ZOOM=140 opens at that zoom (10 % steps), for screenshot comparisons.
        if let Some(z) = std::env::var("BLUEOFFICE_ZOOM")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            self.view.handle(Input::Zoom((z - 100.0) / 10.0), &m);
        }
        // BLUEOFFICE_ACTIONS="insert.table.3x3;table.insertRowBelow" runs interface commands
        // at start, for screenshot comparisons without sending input to the desktop.
        if let Ok(ids) = std::env::var("BLUEOFFICE_ACTIONS") {
            for id in ids.split(';').filter(|s| !s.is_empty()) {
                self.view.run_interface_command(id, &m);
            }
            self.handle_requests();
            let m = Measure(self.gpu.as_ref().map(|g| &g.device));
            self.view.refresh(&m);
        }
        Ok(())
    }

    fn input(&mut self, input: Input, age_ms: u32) {
        let kind = match &input {
            Input::Text(_) => "text",
            Input::Key(..) => "key",
            Input::Wheel(_) => "wheel",
            Input::Press { .. } => "press",
            Input::Drag { .. } => "drag",
            Input::Resize { .. } => "resize",
            Input::Scale(_) => "scale",
            Input::Blink => "blink",
            Input::Move { .. } => "move",
            Input::Release { .. } => "release",
            Input::Tick => "tick",
            Input::Maximized(_) => "maximized",
            Input::Leave => "leave",
            Input::Zoom(_) => "zoom",
            Input::Context { .. } => "context",
            Input::Preedit(_) => "preedit",
        };
        let start = Instant::now();
        // BLUEOFFICE_INPUT_LOG=1 (measurement scripts): each pointer input on stderr.
        if std::env::var_os("BLUEOFFICE_INPUT_LOG").is_some() && !matches!(kind, "blink" | "tick") {
            eprintln!("input {input:?}");
        }
        // Ctrl with a click selects a sentence (its MK_CONTROL flag, set for posted clicks too).
        if matches!(input, Input::Press { .. }) {
            self.view.set_pointer_mods(win32::mouse_mods());
        }
        // The context menu offers the paste options the clipboard's content allows.
        if matches!(input, Input::Context { .. }) {
            let (i, h, t) = win32::clipboard_kinds();
            self.view.set_clipboard_kinds(i, h, t);
        }
        // Ctrl at the drop copies dragged text instead of moving it.
        if matches!(input, Input::Release { .. }) {
            self.view.set_release_mods(win32::mouse_mods());
        }
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        let mut redraw = self.view.handle(input, &m);
        // Read Aloud follows the voice: the word being spoken is selected (round 16).
        if kind == "tick" && self.view.reading_aloud() {
            let word = if speech_muted() {
                None
            } else {
                VOICE.with(|v| v.borrow().word())
            };
            redraw |= self.view.speech_word(word);
        }
        let t_view = start.elapsed();
        redraw |= self.handle_requests();
        let t_req = start.elapsed();
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        redraw |= self.view.refresh(&m);
        // Performance log: the parts of an input that took long (one line each).
        if let Some(file) = self
            .perf
            .as_mut()
            .filter(|_| start.elapsed().as_millis() >= 10)
        {
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
            let _ = writeln!(
                file,
                r#"{{"slow":"{kind}","view_ms":{:.3},"requests_ms":{:.3},"refresh_ms":{:.3},"measures":{:?}}}"#,
                ms(t_view),
                ms(t_req.saturating_sub(t_view)),
                ms(start.elapsed().saturating_sub(t_req)),
                SLOW_MEASURES.with(|s| s.borrow().join("; "))
            );
        }
        SLOW_MEASURES.with(|s| s.borrow_mut().clear());
        if !redraw {
            return;
        }
        // The frame is drawn once the message queue is empty (win32::run).
        self.dirty = true;
        if !matches!(kind, "blink" | "move" | "tick") {
            let p = self.pending_input.get_or_insert(PendingInput {
                first: start,
                kind,
                age_ms,
                handle: std::time::Duration::ZERO,
                count: 0,
            });
            p.handle += start.elapsed();
            p.count += 1;
        }
    }

    fn text_scale_changed(&mut self) {
        refresh_text_scale();
    }

    fn resized(&mut self, width: u32, height: u32) {
        if let Some(gpu) = self.gpu.as_mut() {
            if let Err(e) = gpu.surface.resize(&gpu.device, width, height) {
                eprintln!("resize: {e}");
            }
        }
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.view.handle(
            Input::Resize {
                width: width as f32,
                height: height as f32,
            },
            &m,
        );
        let _ = self.render();
    }

    fn moved(&mut self, hwnd: isize) {
        let Some(gpu) = self.gpu.as_mut() else { return };
        match gpu.device.update_window_monitor(hwnd) {
            Ok(true) => {
                self.view.invalidate_page_images();
                self.dirty = true;
            }
            Ok(false) => {}
            Err(e) => eprintln!("monitor text settings: {e}"),
        }
    }

    fn paint(&mut self) {
        if let Err(e) = self.render() {
            eprintln!("render: {e}");
        }
    }

    fn caret(&self) -> Option<[f32; 4]> {
        self.view.caret_rect()
    }

    fn nc_hit(&self, x: f32, y: f32) -> NcHit {
        self.view.nc_hit(x, y)
    }

    fn close_requested(&mut self) -> bool {
        if !self.view.view().modified() {
            return true;
        }
        let name = document_name(self.file.as_deref(), "Document1");
        match close::ask(self.hwnd, APP, &Question::new(self.view.strings(), &name)) {
            Leave::Save => self.save(),
            Leave::Discard => true,
            Leave::Cancel => false,
        }
    }

    fn unsaved(&mut self) -> bool {
        self.view.view().modified()
    }

    fn window_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.pending)
    }

    fn wants_frame(&self) -> bool {
        self.dirty || self.view.animating()
    }

    fn cursor(&self) -> Option<u8> {
        Some(self.view.cursor())
    }

    fn frame_waitable(&self) -> Option<isize> {
        self.gpu.as_ref().map(|g| g.surface.waitable())
    }

    fn frame_waited(&mut self) {
        if let Some(g) = self.gpu.as_mut() {
            g.surface.frame_waited();
        }
    }

    fn accepts_drops(&self) -> bool {
        true
    }

    fn drag_over(&mut self, x: f32, y: f32) -> bool {
        let ok = self.view.drag_over(x, y);
        self.dirty = true;
        ok
    }

    fn drag_leave(&mut self) {
        self.view.drag_leave();
        self.dirty = true;
    }

    fn drop_data(&mut self, x: f32, y: f32, copy: bool, data: win32::ole_drag::DropData) -> bool {
        let ok = self
            .view
            .drop_data(x, y, copy, data.internal, data.html, data.text);
        self.handle_requests();
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.view.refresh(&m);
        self.dirty = true;
        ok
    }

    fn drag_done(&mut self, effect: u32) {
        self.view.drag_done(effect);
        self.handle_requests();
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.view.refresh(&m);
        self.dirty = true;
    }

    fn frame(&mut self) {
        self.dirty = false;
        let now = self.clock.elapsed().as_secs_f64() * 1e3;
        self.view.advance(now);
        if let Err(e) = self.render() {
            eprintln!("render: {e}");
        }
        if let (Some(file), Some(p)) = (self.perf.as_mut(), self.pending_input.take()) {
            let total = p.first.elapsed();
            let _ = writeln!(
                file,
                r#"{{"input":"{}","inputs":{},"age_ms":{},"handle_ms":{:.3},"prepare_ms":{:.3},"paint_ms":{:.3},"submit_ms":{:.3},"present_ms":{:.3},"total_ms":{:.3}}}"#,
                p.kind,
                p.count,
                p.age_ms,
                p.handle.as_secs_f64() * 1e3,
                self.last_frame[0].as_secs_f64() * 1e3,
                self.last_frame[1].as_secs_f64() * 1e3,
                self.last_frame[2].as_secs_f64() * 1e3,
                total.saturating_sub(p.handle).as_secs_f64() * 1e3,
                total.as_secs_f64() * 1e3 + f64::from(p.age_ms),
            );
        }
    }
}

/// The security zone of a file's Mark of the Web: `ZoneId` of its `Zone.Identifier`
/// alternate data stream (3 Internet, 4 Restricted sites), 0 when it has none. Round 21:
/// such files open in Protected View. `BLUEOFFICE_ZONE` overrides it for scripted checks.
fn download_zone(path: &std::path::Path) -> u32 {
    if let Some(z) = std::env::var("BLUEOFFICE_ZONE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return z;
    }
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    std::fs::read_to_string(std::path::PathBuf::from(stream))
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                l.trim()
                    .strip_prefix("ZoneId=")
                    .and_then(|v| v.trim().parse().ok())
            })
        })
        .unwrap_or(0)
}
