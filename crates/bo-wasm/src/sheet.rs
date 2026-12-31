//! BlueSheet engine for JavaScript (`bo_engine::SheetEngine`). JSON in/out,
//! viewport coordinates and sizes in points.

use bo_engine::sheet::{SheetEngine, ViewRequest};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// Spreadsheet engine handle exported to JavaScript.
#[wasm_bindgen]
pub struct WasmSheet {
    inner: SheetEngine,
}

#[wasm_bindgen]
impl WasmSheet {
    /// Creates an engine with no workbook open (call `open` or `newWorkbook`).
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmSheet {
        let mut inner = SheetEngine::new();
        inner.set_recalc_on_open(true);
        WasmSheet { inner }
    }

    /// Loads a Hunspell spelling dictionary (`.aff`, `.dic` bytes) for English cell text.
    #[wasm_bindgen(js_name = loadDictionary)]
    pub fn load_dictionary(&mut self, aff: &[u8], dic: &[u8]) -> Result<(), JsError> {
        self.inner.load_dictionary(aff, dic).map_err(err)
    }

    /// Registers a font file (TTF/OTF bytes) and returns its face id.
    #[wasm_bindgen(js_name = addFont)]
    pub fn add_font(&mut self, bytes: Vec<u8>) -> usize {
        self.inner.add_font(bytes)
    }

    /// Clock for `NOW()`/`TODAY()`: milliseconds from 1970-01-01 00:00 on the local clock.
    #[wasm_bindgen(js_name = setNow)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn set_now(&mut self, unix_ms: f64) {
        self.inner.set_now_ms(unix_ms.max(0.0) as u64);
    }

    /// Sets the BCP 47 locale (e.g. `vi-VN`) used for number formats and input parsing.
    #[wasm_bindgen(js_name = setLocale)]
    pub fn set_locale(&mut self, tag: &str) {
        self.inner.set_locale(tag);
    }

    /// Opens a workbook (decrypting it with `password` when it is protected,
    /// [MS-OFFCRYPTO]); returns `WorkbookInfo` JSON. Errors `password required` /
    /// `wrong password` ask for one.
    // wasm-bindgen passes optional strings by value.
    #[allow(clippy::needless_pass_by_value)]
    pub fn open(
        &mut self,
        bytes: &[u8],
        name: &str,
        password: Option<String>,
    ) -> Result<String, JsError> {
        crate::heap::reserve_for_package(bytes, crate::heap::SHEET_FACTOR);
        Ok(json(
            &self
                .inner
                .open_with_password(bytes, name, password.as_deref())
                .map_err(err)?,
        ))
    }

    /// Builds about `cells` cells of the formula engine a file was opened without, for idle
    /// time after the first view; returns whether there is more to build.
    #[wasm_bindgen(js_name = prepareCalculation)]
    pub fn prepare_calculation(&mut self, cells: usize) -> bool {
        self.inner.prepare_calculation_slice(cells)
    }

    /// Opens a new empty workbook (one sheet) under the document name `name`; returns its info as JSON.
    #[wasm_bindgen(js_name = newWorkbook)]
    pub fn new_workbook(&mut self, name: &str) -> Result<String, JsError> {
        Ok(json(&self.inner.new_workbook(name).map_err(err)?))
    }

    /// Workbook info (sheets, sizes, …) as JSON.
    pub fn info(&self) -> Result<String, JsError> {
        Ok(json(&self.inner.info().map_err(err)?))
    }

    /// Display list (page JSON) of a viewport.
    pub fn render(
        &mut self,
        sheet: usize,
        scroll_x: f64,
        scroll_y: f64,
        width: f64,
        height: f64,
    ) -> Result<String, JsError> {
        let req = ViewRequest {
            sheet,
            scroll_x,
            scroll_y,
            width,
            height,
        };
        self.inner.render_json(&req).map_err(err)
    }

    /// Hit-tests the point (`x`, `y`, viewport px) in the view of `sheet` scrolled to
    /// (`scroll_x`, `scroll_y`) with the given viewport size; returns the hit as JSON.
    #[wasm_bindgen(js_name = hitTest)]
    #[allow(clippy::too_many_arguments)]
    pub fn hit_test(
        &mut self,
        sheet: usize,
        scroll_x: f64,
        scroll_y: f64,
        width: f64,
        height: f64,
        x: f64,
        y: f64,
    ) -> Result<String, JsError> {
        let req = ViewRequest {
            sheet,
            scroll_x,
            scroll_y,
            width,
            height,
        };
        Ok(json(&self.inner.hit_test(&req, x, y).map_err(err)?))
    }

    /// Rectangle in the same view of the range `(r0, c0)`–`(r1, c1)` (0-based), as JSON.
    #[wasm_bindgen(js_name = rangeRect)]
    #[allow(clippy::too_many_arguments)]
    pub fn range_rect(
        &mut self,
        sheet: usize,
        scroll_x: f64,
        scroll_y: f64,
        width: f64,
        height: f64,
        r0: u32,
        c0: u32,
        r1: u32,
        c1: u32,
    ) -> Result<String, JsError> {
        let req = ViewRequest {
            sheet,
            scroll_x,
            scroll_y,
            width,
            height,
        };
        Ok(json(
            &self
                .inner
                .range_rect(&req, (r0, c0), (r1, c1))
                .map_err(err)?,
        ))
    }

    /// Size `[width, height, more]` of the used area of `sheet`, for the scrollbars; `more` is 1
    /// while rows below the window are not fitted to their content yet: ask again.
    #[wasm_bindgen(js_name = contentSize)]
    pub fn content_size(&mut self, sheet: usize) -> Result<Vec<f64>, JsError> {
        let (w, h, more) = self.inner.content_step(sheet).map_err(err)?;
        Ok(vec![w, h, f64::from(u8::from(more))])
    }

    /// Formula-bar details of the cell at (`row`, `col`), 0-based: address, input and display text as JSON.
    pub fn cell(&self, sheet: usize, row: u32, col: u32) -> Result<String, JsError> {
        Ok(json(&self.inner.cell(sheet, row, col).map_err(err)?))
    }

    /// `cells` = JSON `[[row, col, "input"], …]`, applied as one undo step.
    #[wasm_bindgen(js_name = setInputs)]
    pub fn set_inputs(&mut self, sheet: usize, cells: &str) -> Result<(), JsError> {
        let v: Vec<(u32, u32, String)> = serde_json::from_str(cells).map_err(err)?;
        self.inner.set_inputs(sheet, &v).map_err(err)
    }

    /// Inserts (`delete` = false) or deletes `count` rows (`rows`) or columns at index `at`.
    pub fn structural(
        &mut self,
        sheet: usize,
        rows: bool,
        at: u32,
        count: u32,
        delete: bool,
    ) -> Result<(), JsError> {
        self.inner
            .structural(sheet, rows, at, count, delete)
            .map_err(err)
    }

    /// Undoes the last edit; false when there is nothing to undo.
    pub fn undo(&mut self) -> Result<bool, JsError> {
        self.inner.undo().map_err(err)
    }

    /// Redoes the last undone edit; false when there is nothing to redo.
    pub fn redo(&mut self) -> Result<bool, JsError> {
        self.inner.redo().map_err(err)
    }

    /// Adds a sheet (default name when `name` is absent) and returns its index.
    #[wasm_bindgen(js_name = addSheet)]
    #[allow(clippy::needless_pass_by_value)] // wasm-bindgen needs owned Option<String>
    pub fn add_sheet(&mut self, name: Option<String>) -> Result<usize, JsError> {
        self.inner.add_sheet(name.as_deref()).map_err(err)
    }

    /// Renames sheet `sheet`; the name must be unique and valid (≤ 31 chars, no `[]:*?/` or backslash).
    #[wasm_bindgen(js_name = renameSheet)]
    pub fn rename_sheet(&mut self, sheet: usize, name: &str) -> Result<(), JsError> {
        self.inner.rename_sheet(sheet, name).map_err(err)
    }

    /// Deletes sheet `sheet`.
    #[wasm_bindgen(js_name = deleteSheet)]
    pub fn delete_sheet(&mut self, sheet: usize) -> Result<(), JsError> {
        self.inner.delete_sheet(sheet).map_err(err)
    }

    /// Binds the workbook to a collaboration session; returns the change to
    /// publish when seeding (JSON `CollabChange`).
    #[wasm_bindgen(js_name = collabStart)]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn collab_start(&mut self, seed: bool, client_id: f64) -> Result<String, JsError> {
        self.inner
            .collab_start_json(seed, client_id.max(0.0) as u64)
            .map_err(err)
    }

    /// Local changes since the last call (JSON `CollabChange`).
    #[wasm_bindgen(js_name = collabLocal)]
    pub fn collab_local(&mut self) -> Result<String, JsError> {
        self.inner.collab_local_json().map_err(err)
    }

    /// Applies a replica change; returns the workbook info JSON.
    #[wasm_bindgen(js_name = collabApply)]
    pub fn collab_apply(&mut self, json: &str) -> Result<String, JsError> {
        self.inner.collab_apply_json(json).map_err(err)
    }

    /// The mode shapes are shared in (`SheetEngine::collab_sync_json`).
    #[wasm_bindgen(js_name = collabSync)]
    pub fn collab_sync(
        &mut self,
        old: bool,
        leader: bool,
        settled: bool,
    ) -> Result<String, JsError> {
        self.inner
            .collab_sync_json(old, leader, settled)
            .map_err(err)
    }

    /// Leaves the collaboration session; local editing continues.
    #[wasm_bindgen(js_name = collabStop)]
    pub fn collab_stop(&mut self) {
        self.inner.collab_stop();
    }

    /// Editing command (`bo_engine::sheet::SheetCommand` JSON) → JSON result.
    pub fn exec(&mut self, command: &str) -> Result<String, JsError> {
        self.inner.exec_json(command).map_err(err)
    }

    /// `format` = `xlsx` | `csv`.
    pub fn save(&mut self, format: &str, sheet: usize) -> Result<Vec<u8>, JsError> {
        self.inner.save(format, sheet).map_err(err)
    }

    /// Exports the workbook as PDF bytes.
    #[wasm_bindgen(js_name = exportPdf)]
    pub fn export_pdf(&mut self) -> Result<Vec<u8>, JsError> {
        self.inner.export_pdf().map_err(err)
    }

    /// PDF of a print job (JSON `bo_engine::print::PrintOptions`).
    #[wasm_bindgen(js_name = printPdf)]
    pub fn print_pdf(&mut self, json: &str) -> Result<Vec<u8>, JsError> {
        self.inner.print_pdf_json(json).map_err(err)
    }

    /// Sheet `index` of a print job as JSON `{"sheets","copies","index","page"}`.
    #[wasm_bindgen(js_name = printPreview)]
    pub fn print_preview(&mut self, json: &str, index: usize) -> Result<String, JsError> {
        self.inner.print_preview_json(json, index).map_err(err)
    }

    /// Outlines of `glyphs` of font face `face` as JSON paths, for canvas drawing (ADR-0002).
    #[wasm_bindgen(js_name = glyphOutlines)]
    pub fn glyph_outlines(&self, face: u32, glyphs: &[u16]) -> String {
        self.inner.glyph_outlines_json(face, glyphs)
    }
}

impl Default for WasmSheet {
    fn default() -> Self {
        Self::new()
    }
}
