# BlueSheet: phần dữ liệu (phiên cloud, 26/12/2026)

Nhánh `wip/cloud-sheet-data`, gốc `12258291`. Không sửa `docs/PROGRESS.md` và `docs/parity`.

## Đã làm

### 1. SHEET-DM-001, mô hình dữ liệu
- Pivot mô hình có slicer / timeline theo trường, nhóm, trường tính, lọc giá trị và top-N theo measure, mục chiều không có dòng dữ liệu.
- Ô công thức measure chỉ đúng đoạn sai (vị trí ký tự).
- Sửa lỗi có sẵn: nhóm thủ công của pivot lệch thành viên khi làm mới (`manual_groups_keep_their_members_on_refresh`, đã thấy đỏ trước khi sửa).
- Test: bo-sheet `datamodel/tests/pivot_reports.rs`; bo-engine `sheet_datamodel`: `field_slicer_on_a_model_pivot`, `value_and_top_filters_by_measure`, `grouping_and_calculated_field_on_a_model_pivot`, `checks_give_the_place_of_unknown_names`; `dataModel.test.tsx`.
- **Ba test cũ đã đổi kỳ vọng** vì chúng ghi lại giới hạn cũ, cần người xem lại: `multi_table_pivot_matches_a_naive_join`, `model_pivot_survives_a_file_round_trip_and_refresh`, `model_pivot_by_dimension_with_measures_and_undo`.

### 2. SHEET-PQ-001, Lấy và biến đổi dữ liệu
- Cột người dùng thêm (giá trị hoặc công thức) ở lại đúng hàng khi làm mới; đổi tên bảng không mất liên kết với truy vấn và mô hình.
- Thêm 15 bước (thông điệp commit ghi nhầm 16): giữ / bỏ hàng cuối, đảo hàng, chuyển vị, điền, pivot, biến đổi và trích văn bản, gộp cột, nhân đôi cột, cột chỉ mục, làm tròn, phần ngày, bỏ lỗi, thay lỗi.
- Test: bo-query `steps_shape`: `rows_from_the_end_reversed_and_transposed`, `fill_down_and_up`, `pivot_is_the_opposite_of_unpivot`, `text_steps`, `numbers_dates_and_errors`; bo-engine `sheet_query_keep` (7 test: `typed_columns_follow_their_rows`, `formula_columns_fill_new_rows_and_keep_exceptions`, `the_source_gains_and_loses_columns`, `renamed_headers_and_clashing_names`, `cells_below_the_table_are_not_overwritten`, `files_without_recorded_columns_keep_unknown_columns`, `renaming_the_table_keeps_the_links`); `queries.test.tsx`. Bảy test này chưa chạy trên mã cũ để thấy đỏ.

### 3. SHEET-AUDIT-001, SHEET-FLASH-001
- Mũi tên truy vết đi qua `INDIRECT` / `OFFSET` theo giá trị hiện tại, cả hai chiều: `trace_arrows_follow_indirect_and_offset`.
- Flash Fill theo hàng, tự chọn hướng, gợi ý khi gõ: `flash_fill_along_a_row`, `flash_fill_along_a_row_stops_at_a_merged_range`, `flash_fill_suggests_along_a_row_while_typing`, `a_table_filled_downwards_never_reads_the_rows_above`.

### 4. SHEET-PRINT-001, SHEET-FORMCTL-001
- Điều khiển biểu mẫu có trong bản in, xem trước và PDF, đúng chỗ, theo trạng thái ô liên kết; tùy chọn "In đối tượng" lưu trong `.xlsx` (`controlPr/@print`, VML `PrintObject`); nút bấm mới mặc định không in. `sheet_form_print`: `controls_print_with_the_state_of_their_cells`, `a_control_is_where_its_cells_are`, `pages_reach_controls_beyond_the_data`, `not_printing_is_kept_in_the_file`; `formControls.test.tsx`.
- `alignWithMargins="0"`: đầu / chân trang có lề riêng: `header_sides_follow_the_page_margins_or_not`.
- Sửa lỗi có sẵn: PDF từ hộp thoại In mất mọi hình: `print_job_pdf_has_pictures` (đã thấy đỏ khi bỏ phần sửa).
- Ghi chú "như hiển thị": mã đã có sẵn, bỏ qua.

### 5. SHEET-PERF-002, chỉ phần chèn / xóa hàng cột
- Bước hoàn tác chỉ giữ ô bị xóa, công thức bị viết lại, kết quả mảng và phần cài đặt; không chép các ô khác. `undo_and_redo_give_the_identical_workbook`, `several_changes_go_back_one_by_one`, `the_step_holds_only_what_changed`.
- Sửa lỗi có sẵn: chèn / xóa hàng phía trên công thức mảng tràn làm nó thành `#SPILL!`, chèn vào giữa để lại giá trị thừa: `array_results_follow_inserted_and_deleted_rows` (đã thấy lỗi trên mã cũ). Phần này chạm vùng công thức mảng của agent khác, cần để ý khi gộp (`ops.rs` thêm một dòng, mã ở `spill_cells.rs`).

## Kết quả kiểm

- bo-sheet, bo-xlsx, bo-query, bo-formula: qua. sheet-editor: 392 test qua. clippy, fmt, tsc, eslint, prettier: sạch.
- bo-engine toàn bộ: còn **2 test đỏ, đỏ sẵn ở `12258291`** (đã chạy lại ở đó): `recommended_charts_follow_the_data` (`sheet_quick_analysis`), `slide_display_list_snapshots` (`slides`). Đều thuộc biểu đồ, không sửa.
- `bo-cli validate --openxml off` (chỉ cấu trúc OPC): các tệp sinh ra ở mục 1, 2, 4 hợp lệ.
- E2E Chromium (WASM mới): 47 qua, **2 đỏ, đỏ y như vậy ở bản web dựng từ `12258291`**: `sheet-pivot-extras.spec.ts:45` (hộp thoại Field Settings, vùng tránh) và `sheet.spec.ts:22` (tên tệp tải về là `download`, không có `.xlsx`).
  - Đã chạy: `sheet`, `sheet-pivot*`, `sheet-datamodel`, `sheet-query`, `sheet-slicer`, `sheet-timeline`, `sheet-notes`, `sheet-flash-ttc-layout`, `sheet-array-links`, `sheet-views`, `sheet-merged-cells`, `sheet-outline-tools`, `sheet-whatif`, `office-behaviour-sheet-data`.
  - `sheet-notes` đỏ một lần (hết 60 giây chờ tải về, khi máy đang chạy việc khác), chạy lại thì qua; chưa tìm nguyên nhân.

## Chưa kiểm

- OpenXmlValidator (máy không có .NET), Excel, Windows, bản desktop Tauri.
- Chưa có E2E cho tính năng mới (chỉ vitest và test engine).
- Hình điều khiển khi in là kiểu vẽ riêng, chưa so với bản đối chiếu.
- Lề 0,7 in của đầu / chân trang khi `alignWithMargins="0"` là giả định, chưa đo.
- Chưa đo thời gian và bộ nhớ của mục 5.

## Còn lại

- Đổi tên cột ở đầu bảng chưa theo vào mô hình dữ liệu.
- Khi làm mới truy vấn: ghi chú, liên kết và định dạng có điều kiện trên ô người dùng giữ vị trí cũ, không theo hàng; điều kiện AutoFilter bị đặt lại.
- Giao diện "hiện mục không có dữ liệu" nằm ở Field Settings (vùng tránh); engine đã có.
- Flash Fill theo hàng chỉ chạy khi hàng có nhiều ô trống hơn cột.
- Ảnh bitmap nhúng trong metafile của điều khiển ActiveX chưa in.
- Chèn / xóa hàng cột vẫn tính lại cả sổ; "chèn / xóa ô" (dời ô) vẫn chụp cả sổ.
- Xóa hàng chứa ô gốc của công thức mảng thì xóa luôn kết quả của mảng.

## Tệp đã sửa

- `crates/bo-engine/src/sheet.rs`
- `crates/bo-engine/src/sheet/audit_cmd.rs`
- `crates/bo-engine/src/sheet/cmd.rs`
- `crates/bo-engine/src/sheet/flash_cmd.rs`
- `crates/bo-engine/src/sheet/formctl_cmd.rs`
- `crates/bo-engine/src/sheet/formctl_print.rs`
- `crates/bo-engine/src/sheet/model_cmd.rs`
- `crates/bo-engine/src/sheet/notes_cmd.rs`
- `crates/bo-engine/src/sheet/print.rs`
- `crates/bo-engine/src/sheet/print_job.rs`
- `crates/bo-engine/src/sheet/print_tests.rs`
- `crates/bo-engine/src/sheet/query_cmd.rs`
- `crates/bo-engine/src/sheet/structure_undo.rs`
- `crates/bo-engine/src/sheet/structure_undo_tests.rs`
- `crates/bo-engine/src/sheet/table_cmd.rs`
- `crates/bo-engine/src/sheet/view_cmd.rs`
- `crates/bo-engine/tests/sheet_datamodel.rs`
- `crates/bo-engine/tests/sheet_flashfill.rs`
- `crates/bo-engine/tests/sheet_form_print.rs`
- `crates/bo-engine/tests/sheet_query_keep.rs`
- `crates/bo-formula/src/eval.rs`
- `crates/bo-formula/src/functions/lookup.rs`
- `crates/bo-formula/src/trace.rs`
- `crates/bo-formula/src/workbook.rs`
- `crates/bo-model/src/sheet/form_control.rs`
- `crates/bo-query/src/def.rs`
- `crates/bo-query/src/lib.rs`
- `crates/bo-query/src/steps.rs`
- `crates/bo-query/src/steps_shape.rs`
- `crates/bo-query/src/tests.rs`
- `crates/bo-sheet/src/datamodel/check.rs`
- `crates/bo-sheet/src/datamodel/eval.rs`
- `crates/bo-sheet/src/datamodel/expr.rs`
- `crates/bo-sheet/src/datamodel/mod.rs`
- `crates/bo-sheet/src/datamodel/pivot.rs`
- `crates/bo-sheet/src/datamodel/rename.rs`
- `crates/bo-sheet/src/datamodel/tests.rs`
- `crates/bo-sheet/src/datamodel/tests/pivot_reports.rs`
- `crates/bo-sheet/src/lib.rs`
- `crates/bo-sheet/src/ops.rs`
- `crates/bo-sheet/src/pivot/calc.rs`
- `crates/bo-sheet/src/pivot/compute.rs`
- `crates/bo-sheet/src/pivot/compute/model.rs`
- `crates/bo-sheet/src/pivot/mod.rs`
- `crates/bo-sheet/src/pivot/tests.rs`
- `crates/bo-sheet/src/slicer.rs`
- `crates/bo-sheet/src/spill_cells.rs`
- `crates/bo-sheet/src/table.rs`
- `crates/bo-sheet/src/table_reload.rs`
- `crates/bo-sheet/src/timeline.rs`
- `crates/bo-xlsx/src/formctl.rs`
- `docs/cloud/2026-12-26-sheet-data.md`
- `docs/spec-notes/sheet-datamodel.md`
- `docs/spec-notes/sheet-queries.md`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/sheet.ts`
- `packages/platform/src/sheetQuery.ts`
- `packages/platform/src/sheetViews.ts`
- `packages/sheet-editor/src/BlueSheetEditor.tsx`
- `packages/sheet-editor/src/SheetEditor.module.css`
- `packages/sheet-editor/src/dataModel.tsx`
- `packages/sheet-editor/src/formControls.tsx`
- `packages/sheet-editor/src/pageLayout.tsx`
- `packages/sheet-editor/src/pivot-dialogs.tsx`
- `packages/sheet-editor/src/queries.tsx`
- `packages/sheet-editor/src/queryModel.ts`
- `packages/sheet-editor/src/queryMoreSteps.tsx`
- `packages/sheet-editor/test/dataModel.test.tsx`
- `packages/sheet-editor/test/formControls.test.tsx`
- `packages/sheet-editor/test/queries.test.tsx`
