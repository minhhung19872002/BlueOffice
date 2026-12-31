//! BlueReader / BlueEditor host: PDF documents, GPU page images and presentation (safe code
//! only; ADR-0018). Both products run the same host over a [`PdfWindow`].
use crate::win32::{self, Handler};
use bo_gpu_win::{Bitmap, Device, FontSpec, Frame, PageBitmap, TextRendering, WindowSurface};
use bo_pdfread::{PdfDocument, RenderOptions};
use bo_render::{PageList, PathSeg, Rgba};
use bo_ui::{
    EditorWindow, Font, Input, NcHit, Painter, PdfStore, PdfWindow, ReaderRequest, ReaderWindow,
    Request, TextMeasure, TextStyle,
};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Interface text size factor (the Windows text size setting), as `f32` bits.
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);

fn refresh_text_scale() {
    let factor = std::env::var("BLUEOFFICE_TEXT_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|f| (0.5..=3.0).contains(f))
        .unwrap_or_else(win32::text_scale_factor);
    TEXT_SCALE.store(factor.to_bits(), Ordering::Relaxed);
}

/// Interface text size grown by the Windows text size setting (as BlueDoc does).
/// `BO_READER_MEMSTEPS=<file>`: append "<ms since 1970> <step>" and wait 2 s after each
/// start-up step, so an outside sampler can attribute private bytes (round 8 measurements).
fn mem_step(step: &str) {
    let Ok(path) = std::env::var("BO_READER_MEMSTEPS") else {
        return;
    };
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write as _;
        let _ = writeln!(f, "{ms} {step}");
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
}

/// BO_READER_STARTUP=<file>: append <ms since start> <step> for each start-up step and the
/// first frames (round 10 cold-start measurement; no waiting, unlike BO_READER_MEMSTEPS).
fn boot_step(step: &str) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let start = *START.get_or_init(Instant::now);
    let Some(path) = std::env::var_os("BO_READER_STARTUP") else {
        return;
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write as _;
        let _ = writeln!(f, "{:.1} {step}", start.elapsed().as_secs_f64() * 1000.0);
    }
}

fn ui_size(size: f32) -> f32 {
    (size * f32::from_bits(TEXT_SCALE.load(Ordering::Relaxed)) - 0.01).round()
}

/// Installed fonts (their list is kept in `system-fonts.txt`).
fn installed_fonts() -> bo_engine::SystemFontIndex {
    let cache = std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("system-fonts.txt")
    });
    if let Some(dir) = cache.as_ref().and_then(|c| c.parent()) {
        let _ = std::fs::create_dir_all(dir);
    }
    bo_engine::SystemFontIndex::scan_cached(
        &bo_engine::SystemFontIndex::default_dirs(),
        cache.as_deref(),
    )
}

/// Give every document, also those the window makes itself, the bundled stand-ins for the
/// standard 14 fonts and then the installed fonts. Looked up when the first one opens.
fn register_fonts() {
    if std::env::var("BLUEOFFICE_SYSTEM_FONTS").as_deref() != Ok("0") {
        bo_pdfread::use_installed_fonts(installed_fonts);
    }
}

fn open_pdf(path: &std::path::Path) -> Result<PdfDocument, String> {
    open_with(path, "")
}

/// A large file on a drive of this computer is not read into memory.
fn open_with(path: &std::path::Path, password: &str) -> Result<PdfDocument, String> {
    let here = win32::fixed_drive(path);
    stamp38::seen(path);
    PdfDocument::open_file(path, bo_pdfread::standard_fonts(), password, here)
}

fn recent_file(app: &str) -> Option<std::path::PathBuf> {
    let name = if app == "BlueEditor" {
        "editor-recent.txt"
    } else {
        "reader-recent.txt"
    };
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("BlueOffice").join(name))
}

fn load_recent(app: &str) -> Vec<std::path::PathBuf> {
    recent_file(app)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim().is_empty())
                .map(std::path::PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// File › Preferences of BlueReader (`key=value` lines).
fn prefs_file(app: &str) -> Option<std::path::PathBuf> {
    let name = if app == "BlueEditor" {
        "editor-prefs.txt"
    } else {
        "reader-prefs.txt"
    };
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("BlueOffice").join(name))
}

/// Digital IDs (where they are, their public certificates) and trusted certificates of the
/// user, for both apps.
fn ids_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("pdf-identities.txt")
    })
}

/// BlueReader's saved Fill & Sign signatures (round 11).
fn sigs_file() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("BlueOffice")
            .join("reader-signatures.txt")
    })
}

fn save_recent(app: &str, list: &[std::path::PathBuf]) {
    if let Some(f) = recent_file(app) {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text: Vec<String> = list
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let _ = std::fs::write(f, text.join("\n"));
    }
}

/// Open the PDFs named on the command line and run the window (BlueEditor when `editor`).
pub fn run(editor: bool) -> Result<(), String> {
    boot_step("start");
    let app = if editor { "BlueEditor" } else { "BlueReader" };
    let files: Vec<std::path::PathBuf> = std::env::args_os()
        .skip(1)
        .map(|a| whole_path(std::path::Path::new(&a)))
        .collect();
    let prefs = prefs_file(app).and_then(|f| std::fs::read_to_string(f).ok());
    if !single32::own_window(prefs.as_deref()) && single32::hand_over(app, &files) {
        return Ok(());
    }
    // The graphics driver loads (0.3 s) while the file is opened. The device is kept until the
    // window has its own: Direct2D objects stay on the thread that made them.
    let (ready, wait) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let device = Device::new();
        let _ = wait.recv();
        drop(device);
    });
    register_fonts();
    temp36::clean();
    let locale = std::env::var("BLUEOFFICE_LOCALE").unwrap_or_else(|_| "en-US".into());
    let mut window: Box<dyn PdfWindow> = if editor {
        Box::new(EditorWindow::new(&locale))
    } else {
        Box::new(ReaderWindow::new(&locale))
    };
    window.set_recent(load_recent(app));
    if let Some(text) = &prefs {
        window.set_preferences(text);
    }
    window.set_system_dark(win32::dark_apps());
    if let Some(f) = ids_file() {
        window.set_ids_file(f);
    }
    // Signatures of Fill & Sign: the same in both apps, as the digital IDs are.
    if let Some((f, bytes)) = sigs_file().and_then(|f| std::fs::read(&f).ok().map(|b| (f, b))) {
        window.file_picked("sigs11", &f, &bytes);
    }
    for abs in files {
        if window.show_open(&abs) {
            continue;
        }
        let path = &abs;
        match open_pdf(path) {
            Ok(doc) => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                window.open(doc, &name, Some(abs));
            }
            Err(e) if e == bo_pdfread::EARLIER => window.offer_earlier(path, ""),
            Err(e) if e.contains("password") => window.password_needed(path),
            Err(e) => window.set_status(&e),
        }
    }
    recover38::start(window.as_mut());
    boot_step("opened");
    save_recent(app, window.recent());
    let title = window.title();
    let perf = std::env::var_os("BLUEOFFICE_NATIVE_PERF").and_then(|p| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    });
    let initial = title.clone();
    let ended = win32::run(
        &initial,
        Box::new(Shell {
            window,
            gpu: None,
            hwnd: 0,
            title,
            perf,
            pending: Vec::new(),
            dirty: true,
            more: false,
            pending_input: None,
            last_frame: [std::time::Duration::ZERO; 3],
            devmodes: HashMap::new(),
            papers: papers31::Papers::new(print::paper),
            speech: speech::Speech::default(),
            rough: false,
            warm: Some(ready),
            coming: Vec::new(),
        }),
    );
    temp36::close();
    recover38::close();
    ended
}

/// `path` from the root of its drive.
fn whole_path(path: &std::path::Path) -> std::path::PathBuf {
    let abs = std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf());
    let text = abs.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}").into(),
        None => text.trim_start_matches(r"\\?\").to_owned().into(),
    }
}

struct Gpu {
    device: Device,
    surface: WindowSurface,
    pages: HashMap<usize, PageBitmap>,
    /// Page images dropped since the driver's memory was last trimmed, and when that was.
    dropped: usize,
    trimmed: Instant,
    /// Frames drawn since the last trim and when the last one was (idle trim, round 8).
    untrimmed: bool,
    rendered: Instant,
}

struct Store<'a> {
    device: &'a Device,
    pages: &'a mut HashMap<usize, PageBitmap>,
    removed: &'a mut usize,
}

fn pictures(
    images: &HashMap<String, Arc<bo_pdfread::Image>>,
) -> impl Fn(&str) -> Option<Bitmap> + '_ {
    move |id: &str| {
        images.get(id).map(|i| Bitmap {
            width: i.width,
            height: i.height,
            pixels: i.pixels.clone(),
        })
    }
}

impl PdfStore for Store<'_> {
    fn update(
        &mut self,
        key: usize,
        list: &PageList,
        fonts: &bo_text::FontManager,
        images: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
    ) -> Result<(), String> {
        let (w, h) = (
            (list.width * scale).ceil() as u32,
            (list.height * scale).ceil() as u32,
        );
        if self
            .pages
            .get(&key)
            .is_none_or(|b| (b.width, b.height) != (w, h))
        {
            self.pages.remove(&key);
            let b = self.device.create_page_bitmap(list, scale)?;
            self.pages.insert(key, b);
        }
        let bitmap = self.pages.get(&key).ok_or("page bitmap")?;
        let pics = pictures(images);
        self.device
            .draw_page(list, fonts, scale, &pics, None, bitmap)
    }

    fn update_band(
        &mut self,
        key: usize,
        list: &PageList,
        fonts: &bo_text::FontManager,
        images: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
        band: [u32; 4],
    ) -> Result<(), String> {
        let (w, h) = (
            (list.width * scale).ceil() as u32,
            (list.height * scale).ceil() as u32,
        );
        match self.pages.get(&key) {
            Some(bitmap) if (bitmap.width, bitmap.height) == (w, h) => {
                let pics = pictures(images);
                self.device
                    .draw_page(list, fonts, scale, &pics, Some(band), bitmap)
            }
            _ => self.update(key, list, fonts, images, scale),
        }
    }

    fn remove(&mut self, key: usize) {
        if self.pages.remove(&key).is_some() {
            *self.removed += 1;
        }
    }
}

struct WinPainter<'a, 'f> {
    frame: &'a Frame<'f>,
    pages: &'a HashMap<usize, PageBitmap>,
}

impl Painter for WinPainter<'_, '_> {
    fn clear(&mut self, color: Rgba) {
        self.frame.clear(color);
    }
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.frame.fill_rect(x, y, w, h, color);
    }
    fn page(&mut self, index: usize, x: i32, y: i32) {
        if let Some(b) = self.pages.get(&index) {
            self.frame.draw_page(b, x, y);
        }
    }
    fn text(&mut self, text: &str, x: f32, y: f32, style: TextStyle, color: Rgba) {
        self.frame
            .text(text, x, y, ui_size(style.size), style.bold, color);
    }
    fn text_font(&mut self, text: &str, x: f32, y: f32, font: &Font<'_>, color: Rgba) {
        // No family: the interface font grown like interface text (BlueReader's bold 700
        // comment authors).
        if font.family.is_empty() {
            let mut f = spec(font);
            f.family = "Segoe UI";
            f.size = ui_size(font.size);
            self.frame.text_font(text, x, y, &f, color);
            return;
        }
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
    fn page_part(&mut self, index: usize, src: [f32; 4], dest: [f32; 4], opacity: f32) {
        if let Some(b) = self.pages.get(&index) {
            self.frame.draw_page_part(b, src, dest, opacity);
        }
    }
    fn page_part_rotated(
        &mut self,
        index: usize,
        src: [f32; 4],
        dest: [f32; 4],
        opacity: f32,
        degrees: f32,
    ) {
        if let Some(b) = self.pages.get(&index) {
            self.frame
                .draw_page_part_rotated(b, src, dest, opacity, degrees);
        }
    }
}

struct Measure<'a>(Option<&'a Device>);

impl TextMeasure for Measure<'_> {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        match self.0 {
            Some(d) => d.measure_text(text, ui_size(style.size), style.bold),
            None => (
                text.chars().count() as f32 * style.size * 0.55,
                style.size * 1.33,
            ),
        }
    }
    fn measure_font(&self, text: &str, font: &Font<'_>) -> (f32, f32) {
        match self.0 {
            // No family: the interface font, as `text_font` draws it.
            Some(d) if font.family.is_empty() => {
                let mut f = spec(font);
                f.family = "Segoe UI";
                f.size = ui_size(font.size);
                d.measure_font(text, &f)
            }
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
    window: Box<dyn PdfWindow>,
    gpu: Option<Gpu>,
    hwnd: isize,
    title: String,
    perf: Option<std::fs::File>,
    pending: Vec<Request>,
    dirty: bool,
    /// Page images still to draw (prefetch): another frame is wanted.
    more: bool,
    pending_input: Option<PendingInput>,
    /// Last frame: page images, interface paint, end of drawing + present.
    last_frame: [std::time::Duration; 3],
    /// Printer driver settings chosen with the Print dialog's Properties, by printer.
    devmodes: HashMap<String, Vec<u64>>,
    /// Printers' papers, asked in the background.
    papers: papers31::Papers,
    /// Read aloud (made when first used).
    speech: speech::Speech,
    /// Page text is drawn without smoothed edges (Setup Assistant).
    rough: bool,
    /// Files from another start of the app or a drop, not opened yet.
    coming: Vec<std::path::PathBuf>,
    /// Keeps the driver loaded by the start-up thread until the window's device exists.
    warm: Option<std::sync::mpsc::Sender<()>>,
}

struct PendingInput {
    first: Instant,
    kind: &'static str,
    age_ms: u32,
    handle: std::time::Duration,
    count: u32,
}

impl Shell {
    /// Open the files that came from outside; they wait while a dialog is open.
    fn open_coming(&mut self) -> bool {
        self.coming.extend(single32::take());
        if self.coming.is_empty() || self.window.busy() {
            return false;
        }
        for path in std::mem::take(&mut self.coming) {
            let path = whole_path(&path);
            if !self.window.show_open(&path) {
                self.open_path(&path);
            }
        }
        true
    }

    fn open_path(&mut self, path: &std::path::Path) {
        match open_pdf(path) {
            Ok(doc) => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.window.open(doc, &name, Some(path.to_path_buf()));
                save_recent(self.window.app(), self.window.recent());
            }
            Err(e) if e == bo_pdfread::EARLIER => self.window.offer_earlier(path, ""),
            Err(e) if e.contains("password") => self.window.password_needed(path),
            Err(e) => self.window.set_status(&e),
        }
    }

    /// Ask where to write `bytes` (suggested `name`) and write them.
    fn save_bytes(&mut self, name: &str, bytes: &[u8]) -> Option<std::path::PathBuf> {
        self.save_from(name, &|path| bo_savefile::write(path, bytes))
    }

    /// The same with `write` putting the file out.
    fn save_from(
        &mut self,
        name: &str,
        write: &dyn Fn(&std::path::Path) -> std::io::Result<bo_savefile::Written>,
    ) -> Option<std::path::PathBuf> {
        let name = &bo_ui::safe_file_name(name);
        let ext = std::path::Path::new(name)
            .extension()
            .map_or_else(|| "pdf".to_owned(), |e| e.to_string_lossy().to_lowercase());
        let label = format!("{} (*.{ext})", ext.to_uppercase());
        let pattern = format!("*.{ext}");
        let path = win32::file_dialog(true, &[(label.as_str(), pattern.as_str())], name)?;
        write39::result(self.window.as_mut(), &path, write).then_some(path)
    }

    /// Render every page of the active document as PNG at `scale` pixels per point.
    /// SnapShot: part of a page (page points) on the clipboard as a picture at twice the
    /// screen's 100 % size.
    fn snapshot(&mut self, page: usize, rect: [f32; 4]) -> Result<(), String> {
        let gpu = self.gpu.as_ref().ok_or("no device")?;
        let view = self.window.view_mut().ok_or("no document")?;
        let doc = view.doc_mut();
        let scale = 2.0 * 96.0 / 72.0;
        let extra = bo_pdfread::RenderExtra::default();
        let img = paper_image(&gpu.device, doc, page, scale, extra)?;
        let (w, h) = (img.width as usize, img.height as usize);
        let px = |v: f32, max: usize| ((v * scale).round().max(0.0) as usize).min(max);
        let (x0, y0, x1, y1) = (
            px(rect[0], w),
            px(rect[1], h),
            px(rect[2], w),
            px(rect[3], h),
        );
        if x1 <= x0 || y1 <= y0 {
            return Err("empty picture".into());
        }
        let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 {
            out.extend_from_slice(&img.pixels[(y * w + x0) * 4..(y * w + x1) * 4]);
        }
        clip::set_image((x1 - x0) as u32, (y1 - y0) as u32, &out)
    }

    fn render_pngs(&mut self, scale: f32) -> Result<Vec<Vec<u8>>, String> {
        let gpu = self.gpu.as_ref().ok_or("no device")?;
        let view = self.window.view_mut().ok_or("no document")?;
        let doc = view.doc_mut();
        let mut out = Vec::new();
        for i in 0..doc.page_count() {
            let extra = bo_pdfread::RenderExtra::default();
            let img = paper_image(&gpu.device, doc, i, scale, extra)?;
            let mut png_bytes = Vec::new();
            {
                let mut enc = png::Encoder::new(&mut png_bytes, img.width, img.height);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                let mut w = enc.write_header().map_err(|e| e.to_string())?;
                w.write_image_data(&img.pixels).map_err(|e| e.to_string())?;
            }
            out.push(png_bytes);
        }
        Ok(out)
    }

    /// From Scanner: the pictures of one go of the system's scan window, in the order of their
    /// names, then the end of them. They are on the disk only until they are read.
    fn scan36(&mut self) {
        let done = std::path::Path::new("scan");
        let said = match temp36::folder() {
            Ok(dir) => {
                let r = win32::scan(self.hwnd, &dir);
                let list = std::fs::read_dir(&dir).into_iter().flatten().flatten();
                let mut files: Vec<_> = list.map(|e| e.path()).collect();
                // "Scan (2)" before "Scan (10)".
                files.sort_by_key(|p| (p.as_os_str().len(), p.clone()));
                for f in files {
                    if let Ok(bytes) = std::fs::read(&f) {
                        self.window.file_picked("scan36", &f, &bytes);
                    }
                }
                temp36::remove(&dir);
                match r {
                    Ok(true) => String::new(),
                    Ok(false) => "none".to_owned(),
                    Err(e) => e,
                }
            }
            Err(e) => e,
        };
        self.window.file_picked("scan36done", done, said.as_bytes());
    }

    /// Ask the driver of the printer chosen in the Print dialog for its paper.
    /// Write the job as a PDF file; of a batch one file per document.
    fn print_to_file(&mut self, s: &bo_ui::PrintSettings) {
        let devmode = self.devmodes.get(&s.printer).cloned();
        let batch = self.window.take_batch();
        let mut jobs = Vec::new();
        for i in &batch {
            if let Some(view) = self.window.view_at_mut(*i) {
                let all = bo_ui::PrintSettings {
                    pages: (0..view.page_count()).collect(),
                    view: None,
                    ..s.clone()
                };
                let name = format!("{} {}", self.window.title(), jobs.len() + 1);
                let view = self.window.view_at_mut(*i);
                jobs.extend(view.map(|v| {
                    (
                        topdf40::file(v.doc(), &name, &all, devmode.as_deref()),
                        name,
                    )
                }));
            }
        }
        if batch.is_empty() {
            let name = self.window.title();
            let view = self.window.view_mut();
            jobs.extend(view.map(|v| (topdf40::file(v.doc(), &name, s, devmode.as_deref()), name)));
        }
        let mut total = 0;
        for (job, name) in jobs {
            match job {
                Ok((bytes, n)) => {
                    let stem = name.strip_suffix(".pdf").unwrap_or(&name);
                    // Its own name would offer to replace the document.
                    let name =
                        format!("{stem} - {}.pdf", self.window.text("pdfPrint.printed", &[]));
                    if self.save_bytes(&name, &bytes).is_some() {
                        total += n;
                    }
                }
                Err(e) => {
                    let status = self.window.text("pdfPrint.failed", &[("error", &e)]);
                    self.window.set_status(&status);
                    return;
                }
            }
        }
        if total > 0 {
            let status = self
                .window
                .text("pdfPrint.done", &[("n", &total.to_string())]);
            self.window.set_status(&status);
        }
    }

    fn ask_paper(&mut self) {
        if let Some(name) = self.window.print_printer() {
            let settings = self.devmodes.get(&name).map(Vec::as_slice);
            let answer = if name == self.window.text("pdfPrint.toFile", &[]) {
                topdf40::paper()
            } else {
                self.papers.want(&name, settings)
            };
            self.window.set_print_answer(&name, answer);
        }
    }

    #[allow(clippy::too_many_lines)]
    /// Print through the Windows print path (GDI): each page rendered as a bitmap.
    fn print_pages(&mut self, s: &bo_ui::PrintSettings) {
        if topdf40::ours(s, &self.window.text("pdfPrint.toFile", &[])) {
            self.print_to_file(s);
            return;
        }
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        let title = self.window.title();
        let devmode = self.devmodes.get(&s.printer).map(Vec::as_slice);
        // Batch Print: every ticked document with these settings, all of its pages.
        let batch = self.window.take_batch();
        if !batch.is_empty() {
            let mut total = 0;
            let mut failed = None;
            for i in batch {
                let Some(view) = self.window.view_at_mut(i) else {
                    continue;
                };
                let all = bo_ui::PrintSettings {
                    pages: (0..view.page_count()).collect(),
                    view: None,
                    ..s.clone()
                };
                match print_job(&gpu.device, view.doc_mut(), &title, &all, None, devmode) {
                    Ok(n) => total += n,
                    Err(e) => failed = Some(e),
                }
            }
            let status = match failed {
                None => self
                    .window
                    .text("pdfPrint.done", &[("n", &total.to_string())]),
                Some(e) => self.window.text("pdfPrint.failed", &[("error", &e)]),
            };
            self.window.set_status(&status);
            return;
        }
        let Some(view) = self.window.view_mut() else {
            return;
        };
        let result = print_job(&gpu.device, view.doc_mut(), &title, s, None, devmode);
        let status = match result {
            Ok(n) => self.window.text("pdfPrint.done", &[("n", &n.to_string())]),
            Err(e) => self.window.text("pdfPrint.failed", &[("error", &e)]),
        };
        self.window.set_status(&status);
    }

    #[allow(clippy::too_many_lines)]
    fn handle_requests(&mut self) -> bool {
        let mut redraw = false;
        for r in self.window.take_requests() {
            redraw = true;
            match r {
                ReaderRequest::Open(Some(path)) => self.open_path(&path),
                ReaderRequest::Open(None) => {
                    let filters = [("PDF (*.pdf)", "*.pdf"), ("All files", "*.*")];
                    if let Some(path) = win32::file_dialog(false, &filters, "") {
                        self.open_path(&path);
                    }
                }
                ReaderRequest::Save if self.window.path().is_some() => {
                    write39::save(self.window.as_mut());
                }
                // A new document has no file yet: Save asks for one.
                r @ (ReaderRequest::Save | ReaderRequest::SaveAs | ReaderRequest::SaveAsIn(_)) => {
                    let folder = match &r {
                        ReaderRequest::SaveAsIn(d) => Some(d.as_path()),
                        _ => None,
                    };
                    let name = self.window.path().and_then(|p| p.file_name()).map_or_else(
                        || self.window.new_name(),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    let kinds = [("PDF (*.pdf)", "*.pdf")];
                    if let Some(path) = win32::file_dialog_in(folder, true, &kinds, &name) {
                        write39::save_as(self.window.as_mut(), path);
                    }
                }
                ReaderRequest::Print => {
                    // Our own Print dialog with the installed printers; a window without one
                    // prints through the system's PDF print verb.
                    let (mut printers, default) = print::printers();
                    printers.push(self.window.text("pdfPrint.toFile", &[]));
                    let m = Measure(self.gpu.as_ref().map(|g| &g.device));
                    if self.window.open_print(printers, default.as_deref(), &m) {
                        // The drivers answer in the background; the dialog shows at once.
                        self.ask_paper();
                    } else if let Some(view) = self.window.view_mut() {
                        if let Ok(bytes) = view.doc().snapshot() {
                            match temp36::put(temp36::PRINTED, &bytes) {
                                Ok(path) => {
                                    if !win32::shell_open(&path, "print") {
                                        win32::shell_open(&path, "open");
                                    }
                                }
                                Err(e) => self.window.set_status(&e),
                            }
                        }
                    }
                }
                ReaderRequest::PrintPages(settings) => self.print_pages(&settings),
                ReaderRequest::SavePreferences(text) => {
                    if let Some(f) = prefs_file(self.window.app()) {
                        if let Some(dir) = f.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        if let Err(e) = std::fs::write(&f, text) {
                            self.window.set_status(&format!("{}: {e}", f.display()));
                        }
                    }
                }
                ReaderRequest::Speak { text, rate } => {
                    if let Err(e) = self.speech.speak(&text, rate) {
                        self.window.set_status(&e);
                    }
                }
                ReaderRequest::SpeechControl(what) => self.speech.control(what),
                ReaderRequest::PickColour { x, y } => {
                    self.window
                        .colour_picked(win32::window_colour(self.hwnd, x, y));
                }
                ReaderRequest::Snapshot { page, rect } => {
                    if let Err(e) = self.snapshot(page, rect) {
                        self.window.set_status(&e);
                    }
                }
                ReaderRequest::PrinterProperties(name) => {
                    // The driver's own settings dialog, modal to our window.
                    let base = self.devmodes.get(&name).map(Vec::as_slice);
                    if let Some(dm) = print::properties(self.hwnd, &name, base) {
                        self.devmodes.insert(name.clone(), dm);
                        self.papers.changed(&name);
                    }
                    self.ask_paper();
                }
                ReaderRequest::Command(c) if c == "host.printerPaper31" => self.ask_paper(),
                ReaderRequest::Copy(text) => win32::set_clipboard(&text, "", ""),
                ReaderRequest::OpenUrl(url) => {
                    if url.starts_with("http://")
                        || url.starts_with("https://")
                        || url.starts_with("mailto:")
                        // Help > Set to Default PDF Reader: the Windows settings page.
                        || url == "ms-settings:defaultapps"
                    {
                        win32::shell_open(std::path::Path::new(&url), "open");
                    }
                }
                ReaderRequest::Window(w) => self.pending.push(w),
                // BlueEditor's From Clipboard: the bitmap on the clipboard.
                ReaderRequest::Command(c) if c == "host.clipboardImage" => {
                    let dib = clip::get_dib().unwrap_or_default();
                    self.window.file_picked(
                        "clipboardImage",
                        std::path::Path::new("clipboard.bmp"),
                        &dib,
                    );
                }
                // From Clipboard with text on it: a document of that text.
                ReaderRequest::Command(c) if c == "host.clipboardText" => {
                    let text = win32::read_clipboard().2.unwrap_or_default();
                    let p = std::path::Path::new("clipboard.txt");
                    self.window.file_picked("clipboardText", p, text.as_bytes());
                }
                // BlueEditor's From Scanner: the system's own scan window.
                ReaderRequest::Command(c) if c == "host.scan" => self.scan36(),
                // BlueEditor's Ctrl+V while typing: plain text from the clipboard.
                ReaderRequest::Command(c) if c == "host.pasteText" => {
                    let (_, _, text) = win32::read_clipboard();
                    if let Some(t) = text {
                        self.window.file_picked(
                            "pasteText",
                            std::path::Path::new("clipboard.txt"),
                            t.as_bytes(),
                        );
                    }
                }
                // BlueReader's Paste on the page (round 10): a picture, else text.
                ReaderRequest::Command(c) if c == "host.paste10" => {
                    if let Some(dib) = clip::get_dib() {
                        let p = std::path::Path::new("clipboard.bmp");
                        self.window.file_picked("paste10img", p, &dib);
                    } else {
                        let (_, _, text) = win32::read_clipboard();
                        let t = text.unwrap_or_default();
                        let p = std::path::Path::new("clipboard.txt");
                        self.window.file_picked("paste10txt", p, t.as_bytes());
                    }
                }
                // Create Signature (round 11): the system's handwriting fonts for a typed
                // signature (read only when the dialog first opens), a picture to paste.
                ReaderRequest::Command(c) if c == "host.sigfonts11" => {
                    let dir = std::env::var_os("WINDIR")
                        .map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from)
                        .join("Fonts");
                    for (name, file) in [
                        ("Segoe Script", "segoesc.ttf"),
                        ("Ink Free", "Inkfree.ttf"),
                        ("Segoe Print", "segoepr.ttf"),
                        ("Lucida Handwriting", "LHANDW.TTF"),
                    ] {
                        if let Ok(data) = std::fs::read(dir.join(file)) {
                            let mut b = name.as_bytes().to_vec();
                            b.push(0);
                            b.extend_from_slice(&data);
                            self.window
                                .file_picked("sigfont11", std::path::Path::new(file), &b);
                        }
                    }
                }
                ReaderRequest::Command(c) if c == "host.sigpaste11" => {
                    let dib = clip::get_dib().unwrap_or_default();
                    self.window.file_picked(
                        "sig11dib",
                        std::path::Path::new("clipboard.bmp"),
                        &dib,
                    );
                }
                // Fill & Sign's saved signatures (round 11).
                ReaderRequest::Command(c) if c.starts_with("host.sigs11:") => {
                    if let Some(f) = sigs_file() {
                        if let Some(dir) = f.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        if let Err(e) =
                            bo_savefile::write(&f, &c.as_bytes()["host.sigs11:".len()..])
                        {
                            self.window.set_status(&format!("{}: {e}", f.display()));
                        }
                    }
                }
                // Share › Show in Folder: Explorer with the file selected.
                ReaderRequest::Command(c) if c.starts_with("host.reveal:") => {
                    let path = &c["host.reveal:".len()..];
                    if std::path::Path::new(path).is_file() {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(format!("/select,{path}"))
                            .spawn();
                    }
                }
                ReaderRequest::Command(_) => {}
                // Round 28: a folder, or several files, handed over by their paths only.
                ReaderRequest::PickFile { purpose, .. } if purpose.ends_with(".dirpath") => {
                    if let Some(dir) = win32::folder_dialog() {
                        let base = purpose.trim_end_matches(".dirpath");
                        self.window.file_picked(base, &dir, &[]);
                    }
                }
                ReaderRequest::PickFile { purpose, filters } if purpose.ends_with(".pathlist") => {
                    let f: Vec<(&str, &str)> = filters
                        .iter()
                        .map(|(a, b)| (a.as_str(), b.as_str()))
                        .collect();
                    let base = purpose.trim_end_matches(".pathlist");
                    for path in win32::files_dialog(&f) {
                        self.window.file_picked(base, &path, &[]);
                    }
                }
                // BlueEditor round 9: a folder; every file in it matching the filters is
                // handed over in name order with the purpose before ".folder".
                ReaderRequest::PickFile { purpose, filters } if purpose.ends_with(".folder") => {
                    let Some(dir) = win32::folder_dialog() else {
                        continue;
                    };
                    let exts: Vec<String> = filters
                        .iter()
                        .flat_map(|(_, p)| p.split(';'))
                        .filter_map(|p| p.trim().strip_prefix("*."))
                        .map(str::to_ascii_lowercase)
                        .collect();
                    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
                        .map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).collect())
                        .unwrap_or_default();
                    files.retain(|f| {
                        f.is_file()
                            && f.extension().is_some_and(|e| {
                                exts.contains(&e.to_string_lossy().to_ascii_lowercase())
                            })
                    });
                    files.sort();
                    let base = purpose.trim_end_matches(".folder").to_owned();
                    for f in files {
                        if let Ok(bytes) = std::fs::read(&f) {
                            self.window.file_picked(&base, &f, &bytes);
                        }
                    }
                }
                ReaderRequest::PickFile { purpose, filters } => {
                    let f: Vec<(&str, &str)> = filters
                        .iter()
                        .map(|(a, b)| (a.as_str(), b.as_str()))
                        .collect();
                    if let Some(path) = win32::file_dialog(false, &f, "") {
                        match std::fs::read(&path) {
                            Ok(bytes) => self.window.file_picked(&purpose, &path, &bytes),
                            Err(e) => self.window.set_status(&format!("{}: {e}", path.display())),
                        }
                    }
                }
                ReaderRequest::SaveBytes { name, bytes } => {
                    self.save_bytes(&name, &bytes);
                }
                ReaderRequest::SaveOpen { name, bytes } => {
                    if let Some(path) = self.save_bytes(&name, &bytes) {
                        self.open_path(&path);
                    }
                }
                ReaderRequest::SaveOpenParts { name, parts } => {
                    let name = bo_ui::safe_file_name(&name);
                    let kinds = [("PDF (*.pdf)", "*.pdf")];
                    if let Some(path) = win32::file_dialog(true, &kinds, &name) {
                        if write39::signed(self.window.as_mut(), &path, &parts) {
                            save_recent(self.window.app(), self.window.recent());
                        }
                    }
                }
                ReaderRequest::SaveThen {
                    purpose,
                    name,
                    bytes,
                } => {
                    if let Some(path) = self.save_bytes(&name, &bytes) {
                        self.window.file_picked(&purpose, &path, &[]);
                    }
                }
                ReaderRequest::OpenAttachment { name, bytes } => {
                    if let Err(e) = open_attachment(&name, &bytes) {
                        self.window.set_status(&e);
                    }
                }
                ReaderRequest::SaveMany(files) => {
                    // Names can come from inside a document: none leaves the chosen folder.
                    let names = bo_ui::safe_file_names(files.iter().map(|f| f.0.as_str()));
                    let mut files = names.into_iter().zip(files.into_iter().map(|f| f.1));
                    let Some((first, bytes)) = files.next() else {
                        continue;
                    };
                    if let Some(path) = self.save_bytes(&first, &bytes) {
                        let dir = path.parent().map(std::path::Path::to_path_buf);
                        let dir = dir.unwrap_or_default();
                        let (there, new): (Vec<_>, Vec<_>) = files
                            .map(|(name, bytes)| (dir.join(name), bytes))
                            .partition(|f| f.0.exists());
                        write39::many(self.window.as_mut(), &new, 1);
                        if !there.is_empty() {
                            self.window.ask_replace(there);
                            redraw = true;
                        }
                    }
                }
                ReaderRequest::WriteMany(files) => write39::many(self.window.as_mut(), &files, 0),
                ReaderRequest::RenderPages { purpose, scale } => match self.render_pngs(scale) {
                    Ok(pngs) => self.window.pages_rendered(&purpose, pngs),
                    Err(e) => self.window.set_status(&e),
                },
                ReaderRequest::Recover(open) => {
                    let m = Measure(self.gpu.as_ref().map(|g| &g.device));
                    recover38::answer(open, self.window.as_mut(), &m);
                }
                ReaderRequest::OpenWithPassword { path, password } => {
                    let m = Measure(self.gpu.as_ref().map(|g| &g.device));
                    let copy = recover38::unlock(&path, &password, self.window.as_mut(), &m);
                    if let Some(done) = copy {
                        if let Err(e) = done {
                            self.window.set_status(&e);
                        }
                        bo_ui::pdf_ids25::wipe(password);
                        continue;
                    }
                    match open_with(&path, &password) {
                        Ok(doc) => {
                            let name = path
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            self.window.open(doc, &name, Some(path));
                            save_recent(self.window.app(), self.window.recent());
                        }
                        Err(e) if e == bo_pdfread::EARLIER => {
                            self.window.offer_earlier(&path, &password);
                        }
                        Err(e) => self.window.set_status(&e),
                    }
                    bo_ui::pdf_ids25::wipe(password);
                }
                ReaderRequest::OpenEarlier { path, password } => {
                    let fonts = bo_pdfread::standard_fonts();
                    let read = std::fs::read(&path).map_err(|e| e.to_string());
                    match read.and_then(|b| PdfDocument::open_earlier(b, fonts, &password)) {
                        Ok(doc) => {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let name = name.into_owned();
                            self.window.open(doc, &name, Some(path));
                        }
                        Err(e) => self.window.set_status(&e),
                    }
                    bo_ui::pdf_ids25::wipe(password);
                }
                ReaderRequest::OpenDocument { name, bytes } => {
                    match PdfDocument::open(bytes, bo_pdfread::standard_fonts()) {
                        Ok(doc) => self.window.open_new(doc, &name),
                        Err(e) => self.window.set_status(&e),
                    }
                }
                ReaderRequest::OpenPart { name, bytes } => {
                    match PdfDocument::open(bytes, bo_pdfread::standard_fonts()) {
                        Ok(doc) => self.window.open(doc, &name, None),
                        Err(e) => self.window.set_status(&e),
                    }
                }
            }
        }
        redraw
    }

    fn render(&mut self) -> Result<(), String> {
        let Some(gpu) = self.gpu.as_mut() else {
            return Ok(());
        };
        let t0 = Instant::now();
        if self.rough == self.window.text_smooth() {
            self.rough = !self.rough;
            gpu.device.set_text_rendering(if self.rough {
                TextRendering::Aliased
            } else {
                page_text()
            });
        }
        self.more = self.window.prepare(&mut Store {
            device: &gpu.device,
            pages: &mut gpu.pages,
            removed: &mut gpu.dropped,
        });
        let t1 = Instant::now();
        let (window, pages) = (&mut self.window, &gpu.pages);
        let mut painted = std::time::Duration::ZERO;
        let r = gpu.surface.frame(&gpu.device, |frame| {
            let p0 = Instant::now();
            window.paint(&mut WinPainter { frame, pages });
            painted = p0.elapsed();
        });
        self.last_frame = [t1 - t0, painted, t1.elapsed().saturating_sub(painted)];
        boot_step(if self.more { "frame (more)" } else { "frame" });
        gpu.untrimmed = true;
        gpu.rendered = Instant::now();
        // Page images left the view: give the driver's freed memory back (at most once a
        // second, after the frame).
        if gpu.dropped > 0 && gpu.trimmed.elapsed().as_millis() > 1000 {
            gpu.device.trim();
            gpu.dropped = 0;
            gpu.trimmed = Instant::now();
        }
        let title = self.window.title();
        if title != self.title && self.hwnd != 0 {
            win32::set_title(self.hwnd, &title);
            self.title = title;
        }
        r
    }
}

impl Handler for Shell {
    fn created(&mut self, hwnd: isize, width: u32, height: u32, scale: f32) -> Result<(), String> {
        refresh_text_scale();
        self.hwnd = hwnd;
        uia::install(hwnd);
        autoscroll::install(hwnd);
        single32::install(hwnd, self.window.app());
        mem_step("window");
        boot_step("window");
        let device = Device::new()?;
        mem_step("device");
        self.warm = None;
        boot_step("device");
        if let Err(e) = device.update_window_monitor(hwnd) {
            eprintln!("monitor text settings: {e}");
        }
        device.set_text_rendering(page_text());
        let surface = WindowSurface::new(&device, hwnd, width, height)?;
        mem_step("swap chain");
        boot_step("swap chain");
        self.gpu = Some(Gpu {
            device,
            surface,
            pages: HashMap::new(),
            dropped: 0,
            trimmed: Instant::now(),
            untrimmed: false,
            rendered: Instant::now(),
        });
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.window.handle(Input::Scale(scale), &m);
        self.window.handle(
            Input::Resize {
                width: width as f32,
                height: height as f32,
            },
            &m,
        );
        Ok(())
    }

    fn input(&mut self, input: Input, age_ms: u32) {
        // Commands invoked through UI Automation run on the tick the provider posts.
        if matches!(input, Input::Tick) {
            for (name, answer) in self.papers.answers() {
                self.window.set_print_answer(&name, answer);
                self.more = true;
            }
            if uia::active() {
                uia::update(self.window.accessibility());
            }
            if let Some((page, a, b)) = uia::take_select() {
                self.more |= self.window.select_text(page, a, b);
            }
            self.more |= self.window.set_active(single32::active());
            let (picture, text) = win32::clipboard_has();
            self.more |= self.window.set_clipboard(picture, text);
            if let Some(at) = autoscroll::take_anchor() {
                self.more |= self.window.set_autoscroll(at);
            }
            if let Some(step) = autoscroll::take_step() {
                self.more |= self.window.autoscroll_step(step.0, step.1);
            }
            if let Some(ms) = autoscroll::take_edge() {
                self.more |= self.window.edge_step(ms);
            }
            let keys = uia::take_invokes();
            if !keys.is_empty() {
                let m = Measure(self.gpu.as_ref().map(|g| &g.device));
                for k in keys {
                    self.window.invoke(&k, &m);
                }
                self.more = true;
            }
        }
        match input {
            Input::Tick => recover38::tick(self.window.as_mut()),
            Input::Blink | Input::Move { .. } => {}
            _ => recover38::used(),
        }
        // A second after the last frame, with nothing left to draw, the driver gives back the
        // memory it kept while drawing (`BO_READER_IDLE_TRIM=0` turns it off for measuring).
        if matches!(input, Input::Tick) && !self.more {
            if let Some(gpu) = self.gpu.as_mut() {
                if gpu.untrimmed
                    && gpu.rendered.elapsed().as_millis() > 1000
                    && std::env::var("BO_READER_IDLE_TRIM").as_deref() != Ok("0")
                {
                    gpu.device.trim();
                    gpu.untrimmed = false;
                    gpu.trimmed = Instant::now();
                }
            }
        }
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
        if matches!(kind, "press" | "drag" | "release") {
            self.window.set_pointer_mods(win32::mouse_mods());
        }
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        let mut redraw = self.window.handle(input, &m);
        autoscroll::set_edge(self.window.edge_scroll());
        // Read Aloud follows the voice: the word being spoken is highlighted (round 11).
        if kind == "tick" && self.window.reading() {
            if let Some((pos, len)) = self.speech.word() {
                redraw |= self.window.speech_word(pos, len);
            }
        }
        redraw |= self.handle_requests();
        redraw |= self.open_coming();
        if !redraw {
            return;
        }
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
        self.window.set_system_dark(win32::dark_apps());
    }

    fn resized(&mut self, width: u32, height: u32) {
        if let Some(gpu) = self.gpu.as_mut() {
            if let Err(e) = gpu.surface.resize(&gpu.device, width, height) {
                eprintln!("resize: {e}");
            }
        }
        let m = Measure(self.gpu.as_ref().map(|g| &g.device));
        self.window.handle(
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
        if let Err(e) = gpu.device.update_window_monitor(hwnd) {
            eprintln!("monitor text settings: {e}");
        }
    }

    fn paint(&mut self) {
        if let Err(e) = self.render() {
            eprintln!("render: {e}");
        }
    }

    fn caret(&self) -> Option<[f32; 4]> {
        self.window.caret()
    }

    fn nc_hit(&self, x: f32, y: f32) -> NcHit {
        self.window.nc_hit(x, y)
    }

    fn cursor(&self) -> Option<u8> {
        Some(self.window.cursor())
    }

    fn window_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.pending)
    }

    fn wants_frame(&self) -> bool {
        self.dirty || self.more
    }

    fn close_requested(&mut self) -> bool {
        let ok = self.window.close_requested();
        if ok {
            // The last pages seen are stored before the window goes.
            self.handle_requests();
        } else {
            // BlueEditor shows its question.
            self.dirty = true;
        }
        ok
    }

    fn unsaved(&mut self) -> bool {
        recover38::flush(self.window.as_mut());
        !self.close_requested()
    }

    fn frame(&mut self) {
        self.dirty = false;
        if let Err(e) = self.render() {
            eprintln!("render: {e}");
        }
        if uia::active() {
            uia::update(self.window.accessibility());
            uia::update_text(self.window.access_text());
            uia::set_focus(self.window.access_focus());
        }
        if let (Some(file), Some(p)) = (self.perf.as_mut(), self.pending_input.take()) {
            let total = p.first.elapsed();
            let _ = writeln!(
                file,
                r#"{{"input":"{}","inputs":{},"age_ms":{},"handle_ms":{:.3},"prepare_ms":{:.3},"paint_ms":{:.3},"submit_ms":{:.3},"total_ms":{:.3}}}"#,
                p.kind,
                p.count,
                p.age_ms,
                p.handle.as_secs_f64() * 1e3,
                self.last_frame[0].as_secs_f64() * 1e3,
                self.last_frame[1].as_secs_f64() * 1e3,
                self.last_frame[2].as_secs_f64() * 1e3,
                total.as_secs_f64() * 1e3 + f64::from(p.age_ms),
            );
        }
    }
}

// SnapShot pictures on the clipboard (Win32 calls confined to this child module).
#[path = "reader_clip.rs"]
#[allow(unsafe_code)]
mod clip;

// Read aloud through the Windows speech voice (Win32 calls confined to this child module).
#[path = "reader_speech.rs"]
#[allow(unsafe_code)]
mod speech;

// UI Automation provider (round 12; COM calls confined to this child module).
#[path = "reader_uia.rs"]
#[allow(unsafe_code)]
mod uia;

// Middle-button auto-scroll (round 16; Win32 calls confined to this child module).
#[path = "reader_autoscroll.rs"]
#[allow(unsafe_code)]
mod autoscroll;

// One window for all documents, and dropped files (Win32 calls confined to this child module).
#[path = "reader_single32.rs"]
#[allow(unsafe_code)]
mod single32;

#[path = "reader_paper32.rs"]
mod paper32;
#[path = "reader_papers31.rs"]
mod papers31;
#[path = "reader_print.rs"]
#[allow(unsafe_code)]
mod print;
#[path = "reader_recover38.rs"]
mod recover38;
#[path = "reader_stamp38.rs"]
mod stamp38;
#[path = "reader_temp36.rs"]
mod temp36;
#[path = "reader_topdf40.rs"]
mod topdf40;
#[path = "reader_write39.rs"]
mod write39;
use paper32::{page_image, paper_image, printed_page};

/// Size of a page that says nothing about it.
const NO_SIZE: (f32, f32) = (612.0, 792.0);

fn page_sizes(doc: &PdfDocument) -> Vec<(f32, f32)> {
    (0..doc.page_count())
        .map(|i| doc.page_info(i).map_or(NO_SIZE, |p| (p.width, p.height)))
        .collect()
}

/// Whether the paper lies on its long side.
fn landscape(s: &bo_ui::PrintSettings, sizes: &[(f32, f32)]) -> bool {
    match s.orientation {
        bo_ui::Orientation::Portrait => false,
        bo_ui::Orientation::Landscape => true,
        bo_ui::Orientation::Auto => {
            let first = s.pages.first().and_then(|&i| sizes.get(i));
            first.is_some_and(|(w, h)| w > h)
        }
    }
}

/// The sheets of a job on `area` (points).
fn planned(s: &bo_ui::PrintSettings, sizes: &[(f32, f32)], area: (f32, f32)) -> Vec<bo_ui::Sheet> {
    let size_of = |i: usize| sizes.get(i).copied().unwrap_or(NO_SIZE);
    let plan_opts = bo_ui::PlanOptions {
        scaling: s.scaling,
        auto_rotate: s.auto_rotate,
        auto_center: s.auto_center,
        layout: s.layout,
        copies: s.copies,
        collate: s.collate,
    };
    // Page Setting margins: the plan fills the area inside them, moved by the top / left.
    let [mt, mb, ml, mr] = s.margins;
    let inner = ((area.0 - ml - mr).max(36.0), (area.1 - mt - mb).max(36.0));
    let mut sheets = bo_ui::print_plan_fitted(&s.pages, &size_of, s.view, inner, &plan_opts);
    for sheet in &mut sheets {
        for item in &mut sheet.items {
            item.dest[0] += ml;
            item.dest[1] += mt;
            // Bleed Marks: corner marks at every page's edges.
            item.cut_marks |= s.bleed;
        }
    }
    sheets
}

/// Print `s` from `doc` (the GUI's Print dialog and `--print`); `output` writes the job to a
/// file (print-to-file printers). Returns sheets printed.
fn print_job(
    device: &Device,
    doc: &mut PdfDocument,
    title: &str,
    s: &bo_ui::PrintSettings,
    output: Option<String>,
    devmode: Option<&[u64]>,
) -> Result<usize, String> {
    let sizes = page_sizes(doc);
    let size_of = |i: usize| sizes.get(i).copied().unwrap_or(NO_SIZE);
    let plan = |area: (f32, f32)| planned(s, &sizes, area);
    // A page that cannot be drawn must not come out blank unnoticed.
    let mut missing = None;
    let mut render = |i: usize, scale: f32| -> Option<print::PrintPage> {
        match printed_page(device, doc, i, scale, s) {
            Ok(img) => Some(print::PrintPage {
                width: img.width,
                height: img.height,
                pixels: img.pixels,
            }),
            Err(e) => {
                missing.get_or_insert(format!("{}: {e}", i + 1));
                None
            }
        }
    };
    let options = print::Options {
        grayscale: s.grayscale || s.color == bo_ui::PrintColor::Gray,
        duplex: match s.duplex {
            bo_ui::Duplex::Off => 0,
            bo_ui::Duplex::LongEdge => 1,
            bo_ui::Duplex::ShortEdge => 2,
        },
        output,
        landscape: landscape(s, &sizes),
        max_dpi: if s.as_image {
            s.image_dpi as f32
        } else {
            300.0
        },
        devmode: devmode.map(<[u64]>::to_vec),
        paper: if s.paper_by_page {
            s.pages.first().map(|&i| size_of(i))
        } else {
            s.paper
        },
    };
    let printed = print::print(&s.printer, title, &plan, &size_of, &options, &mut render)?;
    match missing {
        None => Ok(printed),
        Some(page) => Err(page),
    }
}

/// `--print in.pdf <printer> <out-file> [options…]`: print without a window (to a
/// print-to-file printer such as the system's PDF printer when `out-file` is given; `-` prints
/// to the printer's port). Options: `--pages 1-3,5`, `--nup 2|4|6|9|16`, `--order h|hr|v|vr`,
/// `--border`, `--booklet [front|back] [right]`, `--scale fit|shrink|actual|<percent>`,
/// `--duplex long|short`, `--view x,y,w,h` (with one page), `--copies n`, `--uncollated`,
/// `--gray`, `--no-rotate`, `--no-center`.
#[allow(clippy::too_many_lines)]
fn print_tool(args: &[String], doc: &mut PdfDocument, device: &Device) -> Result<(), String> {
    let printer = args.get(2).ok_or("missing printer name")?.clone();
    let out = args.get(3).ok_or("missing output file (or -)")?;
    let n = doc.page_count();
    let mut s = bo_ui::PrintSettings {
        printer,
        copies: 1,
        collate: true,
        pages: (0..n).collect(),
        scaling: bo_ui::PrintScaling::Fit,
        grayscale: false,
        auto_rotate: true,
        auto_center: true,
        layout: bo_ui::PrintLayout::Size,
        duplex: bo_ui::Duplex::Off,
        view: None,
        orientation: bo_ui::Orientation::Portrait,
        what: bo_pdfread::PrintWhat::DocumentAndMarkups,
        as_image: false,
        overprint: false,
        paper_by_page: false,
        image_dpi: 150,
        color: bo_ui::PrintColor::Color,
        paper: None,
        margins: [0.0; 4],
        bleed: false,
    };
    let mut order = bo_ui::PageOrder::Horizontal;
    let mut border = false;
    let mut it = args.iter().skip(4).peekable();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().unwrap_or_default();
        match a.as_str() {
            "--pages" => s.pages = bo_ui::parse_pages(&val(), n),
            "--nup" => {
                s.layout = bo_ui::PrintLayout::Multiple {
                    per_sheet: val().parse().map_err(|_| "--nup wants a number")?,
                    order,
                    border,
                    // The dialog's default Margins: 0.2 inch.
                    margin: 14.4,
                    custom: None,
                }
            }
            "--order" => {
                order = match val().as_str() {
                    "hr" => bo_ui::PageOrder::HorizontalReversed,
                    "v" => bo_ui::PageOrder::Vertical,
                    "vr" => bo_ui::PageOrder::VerticalReversed,
                    _ => bo_ui::PageOrder::Horizontal,
                };
            }
            "--border" => border = true,
            "--booklet" => {
                let mut sides = bo_ui::BookletSides::Both;
                let mut right_binding = false;
                while let Some(w) = it.peek() {
                    match w.as_str() {
                        "front" => sides = bo_ui::BookletSides::Front,
                        "back" => sides = bo_ui::BookletSides::Back,
                        "right" => right_binding = true,
                        _ => break,
                    }
                    it.next();
                }
                s.layout = bo_ui::PrintLayout::Booklet {
                    sides,
                    right_binding,
                    margin: 14.4,
                };
            }
            "--scale" => {
                s.scaling = match val().as_str() {
                    "shrink" => bo_ui::PrintScaling::Shrink,
                    "actual" => bo_ui::PrintScaling::Actual,
                    "fit" => bo_ui::PrintScaling::Fit,
                    v => bo_ui::PrintScaling::Custom(
                        v.parse()
                            .map_err(|_| "--scale wants fit|shrink|actual|percent")?,
                    ),
                }
            }
            "--duplex" => {
                s.duplex = if val() == "short" {
                    bo_ui::Duplex::ShortEdge
                } else {
                    bo_ui::Duplex::LongEdge
                }
            }
            "--view" => {
                let v: Vec<f32> = val().split(',').filter_map(|x| x.parse().ok()).collect();
                if let [x, y, w, h] = v[..] {
                    s.view = Some([x, y, w, h]);
                }
            }
            "--copies" => s.copies = val().parse().unwrap_or(1),
            "--uncollated" => s.collate = false,
            "--gray" => s.grayscale = true,
            "--no-rotate" => s.auto_rotate = false,
            "--no-center" => s.auto_center = false,
            "--landscape" => s.orientation = bo_ui::Orientation::Landscape,
            "--auto-orient" => s.orientation = bo_ui::Orientation::Auto,
            "--as-image" => s.as_image = true,
            "--overprint" => s.overprint = true,
            "--what" => {
                s.what = match val().as_str() {
                    "doc" => bo_pdfread::PrintWhat::Document,
                    "stamps" => bo_pdfread::PrintWhat::DocumentAndStamps,
                    "forms" => bo_pdfread::PrintWhat::FormFields,
                    "annots" => bo_pdfread::PrintWhat::Annotations,
                    _ => bo_pdfread::PrintWhat::DocumentAndMarkups,
                }
            }
            "--tile" => {
                let zoom = val().parse().map_err(|_| "--tile wants a percent")?;
                s.layout = bo_ui::PrintLayout::Tile {
                    zoom,
                    overlap: 0.36,
                    cut_marks: true,
                    labels: true,
                };
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    if let bo_ui::PrintLayout::Multiple {
        order: o,
        border: b,
        ..
    } = &mut s.layout
    {
        *o = order;
        *b = border;
    }
    let output = (out != "-").then(|| {
        std::path::absolute(out).map_or_else(|_| out.clone(), |p| p.display().to_string())
    });
    let t0 = Instant::now();
    // The name of our own entry in the printer list, for this tool.
    let sheets = match &output {
        Some(path) if topdf40::ours(&s, "PDF file") => {
            let (bytes, n) = topdf40::file(doc, "BlueReader", &s, None)?;
            std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))?;
            n
        }
        _ => print_job(device, doc, "BlueReader", &s, output, None)?,
    };
    println!(
        r#"{{"sheets":{sheets},"ms":{:.0}}}"#,
        t0.elapsed().as_secs_f64() * 1e3
    );
    Ok(())
}

/// Gamma, enhanced contrast and ClearType level of PDF page text: the same ink coverage on body
/// text as the reference reader (docs/ui/REPORT-reader.md round 2).
const PDF_TEXT: (f32, f32, f32) = (1.8, 1.0, 1.0);

/// Page text rendering: [PDF_TEXT] unless `BLUEOFFICE_TEXT=system|gray|light|doc` asks for
/// another; `BO_PDF_TEXT=gamma,contrast,level[,gray][,nosym][,nofit]` tunes it for comparisons.
fn page_text() -> TextRendering {
    match std::env::var("BLUEOFFICE_TEXT").as_deref() {
        Ok("system") => return TextRendering::System,
        Ok("gray") => return TextRendering::Grayscale,
        Ok("light") => return TextRendering::light_cleartype(),
        Ok("doc") => return TextRendering::document_default(),
        _ => {}
    }
    let tuned = std::env::var("BO_PDF_TEXT").ok();
    let mut it = tuned.as_deref().unwrap_or("").split(',');
    let mut num = |d: f32| it.next().and_then(|v| v.trim().parse().ok()).unwrap_or(d);
    let (gamma, contrast, level) = (num(PDF_TEXT.0), num(PDF_TEXT.1), num(PDF_TEXT.2));
    let has = |s: &str| tuned.as_deref().is_some_and(|v| v.contains(s));
    let grid_fit = !has("nofit");
    // The reference draws page text with ClearType when the system uses it, grayscale else.
    if has("gray") || !bo_gpu_win::system_cleartype() {
        return TextRendering::GrayscaleTuned {
            gamma,
            contrast,
            grid_fit,
        };
    }
    TextRendering::Tuned {
        gamma,
        contrast,
        level,
        symmetric: !has("nosym"),
        grid_fit,
    }
}

/// `--text in.pdf`: what Select All + Copy puts on the clipboard, page by page (a form feed
/// after each page), for comparing text extraction.
fn text_tool(doc: &mut PdfDocument) -> Result<(), String> {
    use std::io::Write as _;
    let mut out = String::new();
    for i in 0..doc.page_count() {
        let p = doc.render(i, RenderOptions::default())?;
        out.push_str(&bo_pdfread::TextLayer::new(p.chars).text());
        out.push('\u{c}');
    }
    std::io::stdout()
        .write_all(out.as_bytes())
        .map_err(|e| e.to_string())
}

/// `--search in.pdf word`: read every page's text as the search does (from page 1), print the
/// time to the first hit and in all, and the hit count.
fn search_tool(doc: &mut PdfDocument, query: &str, open_ms: f64) -> Result<(), String> {
    let t0 = Instant::now();
    let mut first = None;
    let mut hits = 0;
    for i in 0..doc.page_count() {
        let p = doc.render(i, RenderOptions::default())?;
        let n = bo_pdfread::TextLayer::new(p.chars)
            .find(query, false, false)
            .len();
        if n > 0 && first.is_none() {
            first = Some((i + 1, t0.elapsed().as_secs_f64() * 1e3));
        }
        hits += n;
    }
    let (page, ms) = first.unwrap_or((0, 0.0));
    println!(
        r#"{{"open_ms":{open_ms:.1},"first_hit_page":{page},"first_hit_ms":{ms:.1},"total_ms":{:.1},"hits":{hits},"pages":{}}}"#,
        t0.elapsed().as_secs_f64() * 1e3,
        doc.page_count()
    );
    Ok(())
}

/// Command-line tools: `--render in.pdf <page> out.png [zoom%]`, `--bench in.pdf [pages]` and
/// `--text in.pdf`.
#[allow(clippy::too_many_lines)]
pub fn tool(args: &[String]) -> Result<(), String> {
    register_fonts();
    let path = args.get(1).ok_or("missing PDF path")?;
    let t0 = Instant::now();
    let mut doc = open_pdf(std::path::Path::new(path))?;
    let open_ms = t0.elapsed().as_secs_f64() * 1e3;
    if args[0] == "--text" {
        return text_tool(&mut doc);
    }
    if args[0] == "--search" {
        return search_tool(&mut doc, args.get(2).map_or("", String::as_str), open_ms);
    }
    let device = Device::new()?;
    device.set_text_rendering(page_text());
    if args[0] == "--print" {
        return print_tool(args, &mut doc, &device);
    }
    // 125 % display scale at 100 % zoom unless a zoom is given.
    if args[0] == "--render" {
        let out = args.get(3).ok_or("missing output path")?;
        let zoom: f32 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(100.0);
        // `all` (or `a-b`) with `%d` in the output path: many pages in one run.
        let spec = args.get(2).map_or("1", String::as_str);
        if spec == "all" || spec.contains('-') {
            let pages = if spec == "all" {
                (0..doc.page_count()).collect()
            } else {
                bo_ui::parse_pages(spec, doc.page_count())
            };
            for i in pages {
                let one = out.replace("%d", &(i + 1).to_string());
                if let Err(e) = render_one(&mut doc, &device, i + 1, &one, zoom) {
                    println!("{one}: FAILED {e}");
                }
            }
            return Ok(());
        }
        let page: usize = spec.parse().unwrap_or(1);
        return render_one(&mut doc, &device, page, out, zoom);
    }
    bench_tool(args, &mut doc, &device, open_ms)
}

/// `--render`: one page to a PNG at `zoom` % (125 % display scale).
fn render_one(
    doc: &mut PdfDocument,
    device: &Device,
    page: usize,
    out: &str,
    zoom: f32,
) -> Result<(), String> {
    {
        let scale = zoom / 100.0 * 96.0 / 72.0 * 1.25;
        let extra = bo_pdfread::RenderExtra::default();
        let img = page_image(device, doc, page.saturating_sub(1), scale, extra)?;
        let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.pixels).map_err(|e| e.to_string())?;
        println!("{out}: {}x{}", img.width, img.height);
        Ok(())
    }
}

/// `--bench`: open time, first page, display list and GPU times per page.
fn bench_tool(
    args: &[String],
    doc: &mut PdfDocument,
    device: &Device,
    open_ms: f64,
) -> Result<(), String> {
    let n = doc.page_count();
    let limit: usize = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(n).min(n);
    let scale = 96.0 / 72.0 * 1.25;
    let mut list_ms = Vec::with_capacity(limit);
    let mut gpu_ms = Vec::with_capacity(limit);
    let mut fallbacks = 0;
    let t_first = Instant::now();
    let mut first_ms = 0.0;
    for i in 0..limit {
        let a = Instant::now();
        let p = doc.render(i, RenderOptions::default())?;
        list_ms.push(a.elapsed().as_secs_f64() * 1e3);
        let b = Instant::now();
        let pics = pictures(&p.images);
        let bitmap = device.create_page_bitmap(&p.list, scale)?;
        if device
            .draw_page(&p.list, doc.fonts(), scale, &pics, None, &bitmap)
            .is_err()
        {
            fallbacks += 1;
            let p = doc.render(
                i,
                RenderOptions {
                    text_as_paths: true,
                    ..RenderOptions::default()
                },
            )?;
            let pics = pictures(&p.images);
            device.draw_page(&p.list, doc.fonts(), scale, &pics, None, &bitmap)?;
        }
        gpu_ms.push(b.elapsed().as_secs_f64() * 1e3);
        if i == 0 {
            first_ms = open_ms + t_first.elapsed().as_secs_f64() * 1e3;
        }
    }
    let stat = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let p = |q: f64| {
            v.get(((v.len() as f64 - 1.0) * q).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        (p(0.5), p(0.95), v.last().copied().unwrap_or(0.0))
    };
    let (l50, l95, lmax) = stat(&mut list_ms);
    let (g50, g95, gmax) = stat(&mut gpu_ms);
    println!(
        r#"{{"pages":{n},"rendered":{limit},"open_ms":{open_ms:.1},"first_page_ms":{first_ms:.1},"list_p50":{l50:.2},"list_p95":{l95:.2},"list_max":{lmax:.1},"gpu_p50":{g50:.2},"gpu_p95":{g95:.2},"gpu_max":{gmax:.1},"path_fallbacks":{fallbacks},"faces":{}}}"#,
        doc.fonts().len()
    );
    Ok(())
}

/// Write an attachment to a temporary folder and open it with its associated program. Only
/// documents and pictures (the window asks first; programs and scripts are saved instead).
fn open_attachment(name: &str, bytes: &[u8]) -> Result<(), String> {
    const SAFE: [&str; 21] = [
        "txt", "csv", "tsv", "log", "md", "json", "xml", "png", "jpg", "jpeg", "gif", "bmp", "tif",
        "tiff", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf",
    ];
    let base = bo_ui::safe_file_name(name);
    let ext = std::path::Path::new(&base)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !SAFE.contains(&ext.as_str()) {
        return Err(format!("{base}: not opened"));
    }
    let path = temp36::put(&base, bytes)?;
    win32::shell_open(&path, "open");
    Ok(())
}
