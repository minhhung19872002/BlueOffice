//! What a platform host needs from a PDF window, so one host runs BlueReader and BlueEditor.
use crate::editor_window::EditorWindow;
use crate::reader_view::{PdfStore, ReaderView};
use crate::reader_window::recover38::UnsavedDoc;
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::titlebar::NcHit;
use crate::{Input, Painter, TextMeasure};
use bo_pdfread::PdfDocument;
use std::path::{Path, PathBuf};

/// A PDF window (BlueReader or BlueEditor) as its host drives it.
pub trait PdfWindow {
    /// Handle an input event; true when a new frame is needed.
    fn handle(&mut self, input: Input, m: &dyn TextMeasure) -> bool;
    /// Bring page images up to date; true when more work remains.
    fn prepare(&mut self, store: &mut dyn PdfStore) -> bool;
    /// Paint the window.
    fn paint(&mut self, p: &mut dyn Painter);
    /// Window manager hit test.
    fn nc_hit(&self, x: f32, y: f32) -> NcHit;
    /// Pointer shape.
    fn cursor(&self) -> u8;
    /// Window title.
    fn title(&self) -> String;
    /// Name offered when the document in front is saved for the first time.
    fn new_name(&self) -> String;
    /// Requests since the last call.
    fn take_requests(&mut self) -> Vec<ReaderRequest>;
    /// The active document view.
    fn view_mut(&mut self) -> Option<&mut ReaderView>;
    /// File path of the active document.
    fn path(&self) -> Option<&Path>;
    /// The active document was saved as `path`.
    fn set_path(&mut self, path: PathBuf);
    /// A status message.
    fn set_status(&mut self, s: &str);
    /// The window became the active one or ceased to be; `true` when that shows.
    fn set_active(&mut self, _on: bool) -> bool {
        false
    }
    /// The clipboard has a picture, or text; `true` when that shows. Only whether, never what.
    fn set_clipboard(&mut self, _picture: bool, _text: bool) -> bool {
        false
    }
    /// Open a document in a new tab.
    fn open(&mut self, doc: PdfDocument, name: &str, path: Option<PathBuf>);
    /// Open a document made here, in no file yet: closing it asks to save it.
    fn open_new(&mut self, doc: PdfDocument, name: &str);
    /// Whether a tab that is not in front has the file `path`.
    fn open_elsewhere(&self, _path: &Path) -> bool {
        false
    }
    /// Open `doc`, now the content of the file of the document in front, in place of that one.
    fn replace_front(&mut self, doc: PdfDocument, name: &str, path: PathBuf) {
        self.open(doc, name, Some(path));
    }
    /// Recent files.
    fn recent(&self) -> &[PathBuf];
    /// Recent files remembered by the host.
    fn set_recent(&mut self, recent: Vec<PathBuf>);
    /// Product name (window class, recent file list name).
    fn app(&self) -> &'static str;
    /// The bytes of a file picked for `purpose` ([`ReaderRequest::PickFile`]).
    fn file_picked(&mut self, _purpose: &str, _path: &Path, _bytes: &[u8]) {}
    /// Files of [`ReaderRequest::SaveMany`] that are there already: ask, then
    /// [`ReaderRequest::WriteMany`]. They are left alone by a window that never asks for it.
    fn ask_replace(&mut self, _files: Vec<(PathBuf, Vec<u8>)>) {}
    /// The files of [`ReaderRequest::WriteMany`] were written, or not all of them.
    fn files_written(&mut self, _ok: bool) {}
    /// Pages rendered as PNG for `purpose` ([`ReaderRequest::RenderPages`]).
    fn pages_rendered(&mut self, _purpose: &str, _pngs: Vec<Vec<u8>>) {}
    /// Whether Windows shows apps dark; `true` when the window changes with it.
    fn set_system_dark(&mut self, _dark: bool) -> bool {
        false
    }
    /// The colour of the pixel [`ReaderRequest::PickColour`] asked for.
    fn colour_picked(&mut self, _colour: Option<[u8; 3]>) {}
    /// A file needs a password to open: ask for it (then [`ReaderRequest::OpenWithPassword`]).
    fn password_needed(&mut self, path: &Path) {
        self.set_status(&format!(
            "{}: the document is protected by a password",
            path.display()
        ));
    }
    /// The last save in the file is damaged and an earlier state of it opens: ask (then
    /// [`ReaderRequest::OpenEarlier`]).
    fn offer_earlier(&mut self, _path: &Path, _password: &str) {
        self.set_status(bo_pdfread::EARLIER);
    }
    /// Documents with changes that are in no file, for copies that outlive a crash.
    fn unsaved_docs(&self) -> Vec<UnsavedDoc> {
        Vec::new()
    }
    /// The document of [`UnsavedDoc::key`].
    fn document(&self, _key: usize) -> Option<&PdfDocument> {
        None
    }
    /// A crash left copies of the documents `names`: ask (then [`ReaderRequest::Recover`]).
    fn offer_recovery(&mut self, _names: &[String]) {}
    /// Open such a copy of `path`, with the text that was being typed ([`UnsavedDoc::typing`]).
    fn open_recovered(
        &mut self,
        doc: PdfDocument,
        name: &str,
        path: Option<PathBuf>,
        _typing: &str,
        _m: &dyn TextMeasure,
    ) {
        self.open(doc, name, path);
    }
    /// The document could not be saved.
    fn not_saved(&mut self, error: &str) {
        self.set_status(error);
    }
    /// The signed document saved at `path` still holds what was deleted.
    fn kept_deleted(&mut self, _path: &Path) {}
    /// Text caret in window pixels (for the input method window), when editing text.
    fn caret(&self) -> Option<[f32; 4]> {
        None
    }
    /// Show the window's own Print dialog with these printers; false when it has none (the
    /// host then prints its own way).
    fn open_print(
        &mut self,
        _printers: Vec<String>,
        _default: Option<&str>,
        _m: &dyn TextMeasure,
    ) -> bool {
        false
    }
    /// The user's file of digital IDs and trusted certificates (both apps share it).
    fn set_ids_file(&mut self, _file: PathBuf) {}
    /// Stored preferences (`key=value` lines; BlueReader's File › Preferences).
    fn set_preferences(&mut self, _text: &str) {}
    /// Tab indices a Batch Print prints (taken once); empty for a normal print.
    fn take_batch(&mut self) -> Vec<usize> {
        Vec::new()
    }
    /// Document of tab `i`.
    fn view_at_mut(&mut self, _i: usize) -> Option<&mut ReaderView> {
        None
    }
    /// What a printer answered about its paper, for the open Print dialog.
    fn set_print_answer(&mut self, _name: &str, _answer: crate::PaperAnswer) {}
    /// The printer chosen in the open Print dialog.
    fn print_printer(&self) -> Option<String> {
        None
    }
    /// Shift / Ctrl held with the last mouse message (BlueEditor: Ctrl+drag copies objects).
    fn set_pointer_mods(&mut self, _m: crate::Mods) {}
    /// The window is asked to close; false keeps it open (a question is shown first).
    fn close_requested(&mut self) -> bool {
        true
    }
    /// Interface text `key` with `{{name}}` placeholders filled.
    fn text(&self, key: &str, args: &[(&str, &str)]) -> String;
    /// Reading aloud: the voice is at UTF-16 offset `pos` of the spoken text, a word `len`
    /// long (highlighted on the page); true when a new frame is needed.
    fn speech_word(&mut self, _pos: usize, _len: usize) -> bool {
        false
    }
    /// Reading aloud is on (the host follows the voice's position).
    fn reading(&self) -> bool {
        false
    }
    /// Page text has smoothed edges.
    fn text_smooth(&self) -> bool {
        true
    }
    /// Elements for assistive technology (the host's UI Automation provider); none by default.
    fn accessibility(&self) -> Vec<crate::AccessItem> {
        Vec::new()
    }
    /// Run element `key` of [`Self::accessibility`] (UI Automation Invoke).
    fn invoke(&mut self, _key: &str, _m: &dyn TextMeasure) -> bool {
        false
    }
    /// Key of the element with keyboard focus (UI Automation focus events); none by default.
    fn access_focus(&self) -> Option<String> {
        None
    }
    /// Page text in view for the UI Automation Text pattern; none by default.
    fn access_text(&mut self) -> Option<crate::AccessText> {
        None
    }
    /// Middle-button auto-scroll anchor (none ends it); true when a new frame is needed.
    fn set_autoscroll(&mut self, _at: Option<(f32, f32)>) -> bool {
        false
    }
    /// Select characters `a..=b` of `page` (UI Automation Select on a text range).
    fn select_text(&mut self, _page: usize, _a: usize, _b: usize) -> bool {
        false
    }
    /// Auto-scroll by the pointer's distance `dy` from the anchor over `ms` milliseconds.
    fn autoscroll_step(&mut self, _dy: f32, _ms: f32) -> bool {
        false
    }
    /// A dialog is open: a file from outside has to wait.
    fn busy(&self) -> bool {
        false
    }
    /// Show the tab of the file at `path`; false when it is not open.
    fn show_open(&mut self, _path: &Path) -> bool {
        false
    }
    /// A selection drag is past the view's edge (the host runs a step timer); none by default.
    fn edge_scroll(&self) -> bool {
        false
    }
    /// Edge timer step after `ms` milliseconds; true when a new frame is needed.
    fn edge_step(&mut self, _ms: f32) -> bool {
        false
    }
}

impl PdfWindow for ReaderWindow {
    fn unsaved_docs(&self) -> Vec<UnsavedDoc> {
        self.unsaved_docs38("")
    }
    fn document(&self, key: usize) -> Option<&PdfDocument> {
        self.document38(key)
    }
    fn offer_recovery(&mut self, names: &[String]) {
        self.offer_recovery38(names);
    }
    fn open_recovered(
        &mut self,
        doc: PdfDocument,
        name: &str,
        path: Option<PathBuf>,
        _typing: &str,
        _m: &dyn TextMeasure,
    ) {
        ReaderWindow::open(self, doc, name, path);
        self.mark_recovered38();
    }
    fn busy(&self) -> bool {
        self.busy32()
    }
    fn show_open(&mut self, path: &Path) -> bool {
        self.show_open32(path)
    }
    fn colour_picked(&mut self, colour: Option<[u8; 3]>) {
        self.skins29_picked(colour);
    }
    fn set_system_dark(&mut self, dark: bool) -> bool {
        ReaderWindow::set_system_dark(self, dark)
    }
    fn text_smooth(&self) -> bool {
        ReaderWindow::text_smooth(self)
    }
    fn close_requested(&mut self) -> bool {
        ReaderWindow::close_requested(self)
    }
    fn handle(&mut self, input: Input, m: &dyn TextMeasure) -> bool {
        ReaderWindow::handle(self, input, m)
    }
    fn prepare(&mut self, store: &mut dyn PdfStore) -> bool {
        ReaderWindow::prepare(self, store)
    }
    fn paint(&mut self, p: &mut dyn Painter) {
        ReaderWindow::paint(self, p);
    }
    fn nc_hit(&self, x: f32, y: f32) -> NcHit {
        ReaderWindow::nc_hit(self, x, y)
    }
    fn cursor(&self) -> u8 {
        ReaderWindow::cursor(self)
    }
    fn title(&self) -> String {
        ReaderWindow::title(self)
    }
    fn new_name(&self) -> String {
        self.new_name35()
    }
    fn take_requests(&mut self) -> Vec<ReaderRequest> {
        ReaderWindow::take_requests(self)
    }
    fn view_mut(&mut self) -> Option<&mut ReaderView> {
        ReaderWindow::view_mut(self)
    }
    fn path(&self) -> Option<&Path> {
        ReaderWindow::path(self)
    }
    fn set_path(&mut self, path: PathBuf) {
        ReaderWindow::set_path(self, path);
    }
    fn set_status(&mut self, s: &str) {
        ReaderWindow::set_status(self, s);
    }
    fn set_active(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.active35, on) != on
    }
    fn open(&mut self, doc: PdfDocument, name: &str, path: Option<PathBuf>) {
        ReaderWindow::open(self, doc, name, path);
    }
    fn open_new(&mut self, doc: PdfDocument, name: &str) {
        ReaderWindow::open_new(self, doc, name);
    }
    fn open_elsewhere(&self, path: &Path) -> bool {
        self.open_elsewhere39(path)
    }
    fn replace_front(&mut self, doc: PdfDocument, name: &str, path: PathBuf) {
        self.replace_front39(doc, name, path);
    }
    fn recent(&self) -> &[PathBuf] {
        ReaderWindow::recent(self)
    }
    fn set_recent(&mut self, recent: Vec<PathBuf>) {
        ReaderWindow::set_recent(self, recent);
    }
    fn app(&self) -> &'static str {
        "BlueReader"
    }
    fn open_print(
        &mut self,
        printers: Vec<String>,
        default: Option<&str>,
        m: &dyn TextMeasure,
    ) -> bool {
        ReaderWindow::open_print(self, printers, default, m);
        true
    }
    fn password_needed(&mut self, path: &Path) {
        ReaderWindow::password_needed25(self, path);
    }
    fn offer_earlier(&mut self, path: &Path, password: &str) {
        ReaderWindow::offer_earlier(self, path, password);
    }
    fn not_saved(&mut self, error: &str) {
        ReaderWindow::not_saved(self, error);
    }
    fn kept_deleted(&mut self, path: &Path) {
        ReaderWindow::kept_deleted(self, path);
    }
    fn set_ids_file(&mut self, file: PathBuf) {
        ReaderWindow::set_ids_file(self, file);
    }
    fn set_preferences(&mut self, text: &str) {
        ReaderWindow::set_preferences(self, text);
    }
    fn take_batch(&mut self) -> Vec<usize> {
        ReaderWindow::take_batch(self)
    }
    fn view_at_mut(&mut self, i: usize) -> Option<&mut ReaderView> {
        ReaderWindow::view_at_mut(self, i)
    }
    fn set_print_answer(&mut self, name: &str, answer: crate::PaperAnswer) {
        ReaderWindow::set_print_answer(self, name, answer);
    }
    fn print_printer(&self) -> Option<String> {
        ReaderWindow::print_printer(self)
    }
    fn set_pointer_mods(&mut self, m: crate::Mods) {
        ReaderWindow::set_pointer_mods10(self, m);
    }
    fn file_picked(&mut self, purpose: &str, path: &Path, bytes: &[u8]) {
        if ReaderWindow::file_picked25(self, purpose, path, bytes)
            || ReaderWindow::file_picked24(self, purpose, path, bytes)
            || ReaderWindow::file_picked11(self, purpose, bytes)
            || ReaderWindow::file_picked9(self, purpose, path)
            || ReaderWindow::file_picked10(self, purpose, bytes)
            || ReaderWindow::file_picked19(self, purpose, path, bytes)
        {
            return;
        }
        if !ReaderWindow::file_picked4(self, purpose, bytes) {
            ReaderWindow::file_picked5(self, purpose, path, bytes);
        }
    }
    fn text(&self, key: &str, args: &[(&str, &str)]) -> String {
        ReaderWindow::strings_fmt(self, key, args)
    }
    fn speech_word(&mut self, pos: usize, len: usize) -> bool {
        ReaderWindow::speech_word11(self, pos, len)
    }
    fn reading(&self) -> bool {
        ReaderWindow::reading11(self)
    }
    fn accessibility(&self) -> Vec<crate::AccessItem> {
        ReaderWindow::accessibility31(self)
    }
    fn invoke(&mut self, key: &str, m: &dyn TextMeasure) -> bool {
        ReaderWindow::invoke31(self, key, m)
    }
    fn access_focus(&self) -> Option<String> {
        ReaderWindow::access_focus31(self)
    }
    fn access_text(&mut self) -> Option<crate::AccessText> {
        ReaderWindow::access_text16(self)
    }
    fn set_autoscroll(&mut self, at: Option<(f32, f32)>) -> bool {
        ReaderWindow::set_autoscroll16(self, at)
    }
    fn select_text(&mut self, page: usize, a: usize, b: usize) -> bool {
        ReaderWindow::select_text16(self, page, a, b)
    }
    fn autoscroll_step(&mut self, dy: f32, ms: f32) -> bool {
        ReaderWindow::autoscroll_step16(self, dy, ms)
    }
    fn edge_scroll(&self) -> bool {
        ReaderWindow::edge_scroll17(self)
    }
    fn edge_step(&mut self, ms: f32) -> bool {
        ReaderWindow::edge_step17(self, ms)
    }
}

impl PdfWindow for EditorWindow {
    fn text(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.r.strings_fmt(key, args)
    }
    fn set_clipboard(&mut self, picture: bool, text: bool) -> bool {
        let new = std::mem::replace(&mut self.clipboard40, (picture, text)) != (picture, text);
        let on = picture || text;
        self.r.enabled_override.insert("conv.clipboard", on);
        new
    }
    fn unsaved_docs(&self) -> Vec<UnsavedDoc> {
        self.r.unsaved_docs38(&self.typing38())
    }
    fn document(&self, key: usize) -> Option<&PdfDocument> {
        self.r.document38(key)
    }
    fn offer_recovery(&mut self, names: &[String]) {
        self.r.offer_recovery38(names);
    }
    fn open_recovered(
        &mut self,
        doc: PdfDocument,
        name: &str,
        path: Option<PathBuf>,
        typing: &str,
        m: &dyn TextMeasure,
    ) {
        EditorWindow::open(self, doc, name, path);
        self.r.mark_recovered38();
        self.type_on38(typing, m);
    }
    fn busy(&self) -> bool {
        self.busy32()
    }
    fn show_open(&mut self, path: &Path) -> bool {
        self.show_open32(path)
    }
    fn text_smooth(&self) -> bool {
        self.r.text_smooth()
    }
    fn set_pointer_mods(&mut self, m: crate::Mods) {
        EditorWindow::set_pointer_mods(self, m);
    }
    fn close_requested(&mut self) -> bool {
        EditorWindow::close_requested(self)
    }
    fn handle(&mut self, input: Input, m: &dyn TextMeasure) -> bool {
        EditorWindow::handle(self, input, m)
    }
    fn prepare(&mut self, store: &mut dyn PdfStore) -> bool {
        EditorWindow::prepare(self, store)
    }
    fn paint(&mut self, p: &mut dyn Painter) {
        EditorWindow::paint(self, p);
    }
    fn nc_hit(&self, x: f32, y: f32) -> NcHit {
        EditorWindow::nc_hit(self, x, y)
    }
    fn cursor(&self) -> u8 {
        EditorWindow::cursor(self)
    }
    fn title(&self) -> String {
        EditorWindow::title(self)
    }
    fn new_name(&self) -> String {
        self.r.new_name35()
    }
    fn take_requests(&mut self) -> Vec<ReaderRequest> {
        EditorWindow::take_requests(self)
    }
    fn view_mut(&mut self) -> Option<&mut ReaderView> {
        EditorWindow::view_mut(self)
    }
    fn ask_replace(&mut self, files: Vec<(PathBuf, Vec<u8>)>) {
        self.ask_replace33(files);
    }
    fn files_written(&mut self, ok: bool) {
        self.files_written38(ok);
    }
    fn path(&self) -> Option<&Path> {
        EditorWindow::path(self)
    }
    fn set_path(&mut self, path: PathBuf) {
        EditorWindow::set_path(self, path);
    }
    fn set_status(&mut self, s: &str) {
        EditorWindow::set_status(self, s);
    }
    fn open(&mut self, doc: PdfDocument, name: &str, path: Option<PathBuf>) {
        EditorWindow::open(self, doc, name, path);
    }
    fn open_new(&mut self, doc: PdfDocument, name: &str) {
        EditorWindow::open_new(self, doc, name);
    }
    fn open_elsewhere(&self, path: &Path) -> bool {
        self.r.open_elsewhere39(path)
    }
    fn replace_front(&mut self, doc: PdfDocument, name: &str, path: PathBuf) {
        let old = self.r.key_base();
        EditorWindow::open(self, doc, name, Some(path));
        self.r.close_key39(old);
    }
    fn recent(&self) -> &[PathBuf] {
        EditorWindow::recent(self)
    }
    fn set_recent(&mut self, recent: Vec<PathBuf>) {
        EditorWindow::set_recent(self, recent);
    }
    fn app(&self) -> &'static str {
        "BlueEditor"
    }
    fn file_picked(&mut self, purpose: &str, path: &Path, bytes: &[u8]) {
        EditorWindow::file_picked(self, purpose, path, bytes);
    }
    fn pages_rendered(&mut self, purpose: &str, pngs: Vec<Vec<u8>>) {
        EditorWindow::pages_rendered(self, purpose, pngs);
    }
    fn colour_picked(&mut self, colour: Option<[u8; 3]>) {
        EditorWindow::colour_picked(self, colour);
    }
    fn accessibility(&self) -> Vec<crate::AccessItem> {
        self.accessibility31()
    }
    fn invoke(&mut self, key: &str, m: &dyn TextMeasure) -> bool {
        self.invoke31(key, m)
    }
    fn access_focus(&self) -> Option<String> {
        self.access_focus31()
    }
    fn access_text(&mut self) -> Option<crate::AccessText> {
        self.access_text31()
    }
    fn select_text(&mut self, page: usize, a: usize, b: usize) -> bool {
        self.r.select_text16(page, a, b)
    }
    fn password_needed(&mut self, path: &Path) {
        EditorWindow::password_needed(self, path);
    }
    fn offer_earlier(&mut self, path: &Path, password: &str) {
        self.r.offer_earlier(path, password);
    }
    fn not_saved(&mut self, error: &str) {
        self.r.not_saved(error);
    }
    fn kept_deleted(&mut self, path: &Path) {
        self.r.kept_deleted(path);
    }
    fn caret(&self) -> Option<[f32; 4]> {
        EditorWindow::caret(self)
    }
    // Round 31: BlueEditor shows the same Print dialog as BlueReader.
    fn open_print(
        &mut self,
        printers: Vec<String>,
        default: Option<&str>,
        m: &dyn TextMeasure,
    ) -> bool {
        EditorWindow::open_print31(self, printers, default, m);
        true
    }
    fn set_print_answer(&mut self, name: &str, answer: crate::PaperAnswer) {
        self.r.set_print_answer(name, answer);
    }
    fn print_printer(&self) -> Option<String> {
        self.r.print_printer()
    }
    fn set_ids_file(&mut self, file: PathBuf) {
        self.r.set_ids_file(file);
    }
    fn set_preferences(&mut self, text: &str) {
        self.r.set_quick18(text);
        self.load_access20();
    }
    fn take_batch(&mut self) -> Vec<usize> {
        self.r.take_batch()
    }
    fn view_at_mut(&mut self, i: usize) -> Option<&mut ReaderView> {
        self.r.view_at_mut(i)
    }
}
