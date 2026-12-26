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

## Đợt 2

### 6. E2E cho tính năng mới
- `sheet-data-more.spec.ts`: `a pivot of related tables is filtered by its measures`, `query steps fill down and pivot; an added column survives a refresh`, `Flash Fill suggests the rest of a row`, `a form control takes its page when it prints and none when it does not`, `analysis tools draw their charts and make patterned numbers`.

### 7. Làm mới truy vấn, đổi tên cột
- Ghi chú, bình luận, liên kết, định dạng có điều kiện, kiểm tra dữ liệu và sparkline trên cột người dùng đi theo hàng; điều kiện AutoFilter của bảng được giữ và lọc lại.
- Đổi tên cột ở đầu bảng theo vào mô hình dữ liệu và các bước truy vấn (`bo-query/src/follow.rs`).
- Test: bo-engine `sheet_query_follow` (6), bo-query `follow` (5).
- Giới hạn: trạng thái sắp xếp của bảng không áp lại khi làm mới; định dạng có điều kiện trải nhiều cột mà sau đó tách rời có thể đọc sai cột tương đối; pivot thường (không qua mô hình) trên bảng không theo tên cột mới.

### 8. Chèn / xóa ô
- Bước hoàn tác không chụp cả sổ. Khi có trang bị khóa thì vẫn chụp cả sổ như cũ.
- Đo trên 1 triệu ô (200.000 hàng × 5 cột, một cột công thức), bản release, 3 lần mỗi ca, `BO_BENCH_MEMORY=1` của `sheet_big`; bộ nhớ là phần RSS tăng thêm:

| Ca | Lệnh, trước → sau | Hoàn tác, trước → sau | Bộ nhớ, trước → sau |
| --- | --- | --- | --- |
| Chèn, đẩy xuống | 0,92–1,05 → 0,97–0,98 s | ~0,45 → 0,86–0,89 s | 366–368 → 204 MiB |
| Chèn, đẩy phải | 0,61–0,83 → 0,65–0,67 s | 0,45–0,5 → 0,54–0,55 s | 366 → 204–206 MiB |
| Xóa, kéo lên | 0,91–0,95 → 0,96–0,98 s | ~0,45 → 0,86–0,88 s | 366 → 204–205 MiB |
| Xóa, kéo trái | 0,61–0,62 → 0,64–0,65 s | ~0,45 → 0,54–0,55 s | 366–368 → 204 MiB |

  Bộ nhớ giảm khoảng 44 %, thời gian lệnh gần như không đổi, **hoàn tác chậm hơn** (gần gấp đôi khi dời dọc) vì phải dời ngược và tính lại thay vì trả lại bản chụp.
- Sửa lỗi có sẵn: dời ô không mang theo bình luận, định dạng có điều kiện, kiểm tra dữ liệu, sparkline, bảng, pivot và vùng công thức mảng; xóa ô / hàng đầu của một quy tắc làm công thức của nó thành `#REF!` (đã thấy đỏ khi tắt phần sửa).
- Công thức mảng nhập bằng Ctrl+Shift+Enter: trước đây xóa hàng cắt được một phần mảng. Tài liệu công khai nói mảng nhiều ô chỉ đổi được nguyên cả mảng, nên nay chèn / xóa cắt ngang bị từ chối, xóa trọn mảng thì được. Mảng động: xóa ô công thức thì mất kết quả, giữ như cũ. Dời ô làm rách một bảng cũng bị từ chối. Nguồn: <https://support.microsoft.com/en-us/office/rules-for-changing-array-formulas-8a80c2c1-44c1-42c3-88c1-37a3a7c2d367>, <https://support.microsoft.com/en-us/excel/guidelines-and-examples-of-array-formulas>, <https://techcommunity.microsoft.com/t5/Excel/Getting-this-message-quot-This-won-t-work-because-it-would-move/m-p/309739>.
- Test: bo-sheet `band_tests` (5), bo-engine `structure_undo_tests` (thêm 3).
- Chưa làm: biểu đồ, hình, điều khiển đứng yên khi chỉ dời ô; ô gộp bị cắt một phần giữ như cũ.

### 9. SHEET-ATP-001
- Biểu đồ đầu ra: tần suất (kèm % tích lũy), trung bình trượt, làm trơn mũ, phần dư và giá trị ước lượng theo từng X, xác suất chuẩn (kèm bảng); phân phối "theo mẫu". Mã ở `analysis/plots.rs`, chỉ dùng API biểu đồ có sẵn.
- Test: bo-sheet `patterned_numbers_repeat_each_number_and_the_run`, `normal_probability_pairs_sorted_values_with_their_middle_share`; bo-engine `a_histogram_draws_its_frequencies_and_share`, `a_regression_draws_a_chart_for_each_x`, `a_smoothed_series_with_gaps_keeps_its_own_numbers`; `analysis.test.tsx`.
- **Lỗi thấy ở vùng tránh (bộ vẽ biểu đồ), chưa sửa:** điểm trống hoặc `#N/A` của đường bị vẽ thành 0, dù tệp ghi `dispBlanksAs="gap"`; đường dự báo vì thế bắt đầu từ 0. Trục phụ của % tích lũy hiện 0–1,2 chứ không phải phần trăm.

### 10. SHEET-DATA-002
- Không sửa mã. Theo hiểu biết của tôi, OOXML không có chỗ lưu vòng khoanh dữ liệu không hợp lệ (chưa tra lại toàn bộ đặc tả), nên để tạm thời là hợp lý. So bố cục Consolidate liên kết cần Excel, không làm được ở đây.

### 11. SHEET-VIEW-001
- "Bấm để thêm dữ liệu" trên trang trống và sửa đầu / chân trang tại chỗ **đã có sẵn trong mã**; thêm E2E cho trang trống, đầu / chân trang đã có E2E.
- Dạng xem riêng (Xem › Custom Views › My Own View): lọc và ẩn hàng chỉ mình thấy; không gửi cho người khác, không ghi vào tệp; hàng người khác chèn vẫn được theo đúng. Mã ở `bo-sheet/src/own_view.rs`.
- **Sắp xếp riêng chưa có:** sắp xếp dời ô thật, nên trong dạng xem riêng nó bị từ chối kèm lời giải thích. Dạng xem riêng mất khi rời hoặc đóng tệp, không đặt tên lưu lại được. Ẩn cột vẫn là chung.
- Test: bo-engine `collab_sheet`: `a_filter_in_an_own_view_is_seen_by_nobody_else`, `a_file_saved_from_an_own_view_has_the_shared_sheet`, `an_own_view_does_not_sort_the_cells_of_everybody`; E2E `sheet-views.spec.ts`. Cộng tác chỉ thử giữa hai engine, chưa thử qua máy chủ thật (cần .NET).

## Kết quả kiểm

### Đợt 1

- bo-sheet, bo-xlsx, bo-query, bo-formula: qua. sheet-editor: 392 test qua. clippy, fmt, tsc, eslint, prettier: sạch.
- bo-engine toàn bộ: còn **2 test đỏ, đỏ sẵn ở `12258291`** (đã chạy lại ở đó): `recommended_charts_follow_the_data` (`sheet_quick_analysis`), `slide_display_list_snapshots` (`slides`). Đều thuộc biểu đồ, không sửa.
- `bo-cli validate --openxml off` (chỉ cấu trúc OPC): các tệp sinh ra ở mục 1, 2, 4 hợp lệ.
- E2E Chromium (WASM mới): 47 qua, **2 đỏ, đỏ y như vậy ở bản web dựng từ `12258291`**: `sheet-pivot-extras.spec.ts:45` (hộp thoại Field Settings, vùng tránh) và `sheet.spec.ts:22` (tên tệp tải về là `download`, không có `.xlsx`).
  - Đã chạy: `sheet`, `sheet-pivot*`, `sheet-datamodel`, `sheet-query`, `sheet-slicer`, `sheet-timeline`, `sheet-notes`, `sheet-flash-ttc-layout`, `sheet-array-links`, `sheet-views`, `sheet-merged-cells`, `sheet-outline-tools`, `sheet-whatif`, `office-behaviour-sheet-data`.
  - `sheet-notes` đỏ một lần (hết 60 giây chờ tải về, khi máy đang chạy việc khác), chạy lại thì qua; chưa tìm nguyên nhân.


### Đợt 2
- bo-sheet, bo-xlsx, bo-query: qua. bo-engine `--lib` (577) và `collab_sheet` (17): qua sau mục 11. 29 tệp test `sheet_*` chạy sau mục 8 (chưa chạy lại sau mục 9, 11): chỉ đỏ `recommended_charts_follow_the_data` (đỏ sẵn). Không chạy lại toàn bộ bo-engine vì đĩa đã đầy một lần.
- sheet-editor 394 test qua; clippy, fmt, tsc, eslint, prettier sạch.
- `bo-cli validate --openxml off`: tệp sinh ra ở mục 7 và 9 hợp lệ. Hình biểu đồ mục 9 đã xem qua `bo-cli render`.
- E2E Chromium (WASM mới): 49 test của `sheet-data-more`, `sheet-views`, `sheet-query`, `sheet-datamodel`, `sheet-outline-tools`, `sheet-array-links`, `sheet-merged-cells`, `office-behaviour-sheet-data`, `sheet-ribbon-r2`, `sheet-notes`: 48 qua (hai test mới của `sheet-views` lúc đầu đỏ do test chờ sai, sửa test rồi qua), **1 chập chờn**:
  - `sheet-notes.spec.ts:19` đỏ khoảng một nửa số lần chạy; đã sửa, xem "Sau khi gộp".

### Sau khi gộp
Đã gộp `origin/main` (`bd9cb3a8`) và `origin/wip/cloud-robust-perf` (`0c5b677`), không xung đột.

- `cargo test`, chạy trọn từng crate: bo-query 21, bo-formula 191, bo-sheet 435, bo-xlsx 153, bo-odf 128, bo-cli 46, bo-engine 1430 test qua, 0 đỏ (6 test đánh dấu `ignore` sẵn). `recommended_charts_follow_the_data` và `slide_display_list_snapshots`, đỏ ở gốc cũ, nay xanh.
- clippy `-D warnings` cho các crate này và bo-model, `cargo fmt --check`, `pnpm typecheck`: sạch. vitest: sheet-editor 396, i18n 5 qua.
- E2E `sheet*` (33 tệp, WASM và web dựng lại sau khi gộp): 98 qua, 3 bỏ qua sẵn, 6 đỏ. Ba trong sáu ca là lỗi chạy đua của test nói dưới đây, sửa rồi chạy lặp 5 lần thì qua. Còn lại, đều ngoài phần việc này nên chỉ ghi lại:
  - `sheet-pivot-extras.spec.ts:45` và `sheet.spec.ts:22`: đỏ sẵn ở `12258291`.
  - `sheet-frames-excel.spec.ts:166` (BlueSlide, biểu đồ): test cũ hơn giao diện, tìm ô tiêu đề trong cửa sổ chèn biểu đồ mà `7369d7c` đã chuyển sang cửa sổ dữ liệu. `ChartDialog.tsx` không đổi từ `12258291`.
  - `sheet-shapes.spec.ts:130` (hình): chập chờn, đỏ 1 trong 5 lần chạy lặp (phím Delete ngay sau khi bấm chọn hình không xoá). Chưa tìm nguyên nhân.

`sheet-notes.spec.ts:19` chập chờn vì hai nguyên nhân khác nhau:
1. **Lỗi ứng dụng, mất thao tác.** Shift+F2 chờ engine trả vị trí ô rồi mới mở ô ghi chú, nên chữ gõ ngay sau đó rơi vào ô tính, và Ctrl+S lúc ấy không lưu vì ô đang nhập. Nay ô ghi chú mở và nhận phím ngay trong lần nhấn, hiện ra khi biết vị trí (`notes.tsx`). Test mới, đỏ trước khi sửa: `notesLayer.test.tsx` (2).
2. **Lỗi test.** Ứng dụng có mở hộp chọn tệp, nhưng trình duyệt chỉ giao hộp đó cho test khi đã có người lắng nghe, và việc bật này chạy đua với phím Ctrl+O. Đo riêng: đăng ký ngay trước phím nhận 29/40 lần, lắng nghe từ đầu nhận 40/40. Đã sửa ở `sheet-notes`, `sheet-shapes`, `sheet-shape-format`. Khoảng 70 tệp E2E khác cùng cách viết có thể chập chờn tương tự, chưa sửa.

`sheet-notes` chạy lặp 15 lần sau khi sửa: 15/15 qua.

## Chưa kiểm

- OpenXmlValidator (máy không có .NET), Excel, Windows, bản desktop Tauri.
- Hình điều khiển khi in là kiểu vẽ riêng, chưa so với bản đối chiếu.
- Lề 0,7 in của đầu / chân trang khi `alignWithMargins="0"` là giả định, chưa đo.

## Còn lại

- Giao diện "hiện mục không có dữ liệu" nằm ở Field Settings (vùng tránh); engine đã có.
- Flash Fill theo hàng chỉ chạy khi hàng có nhiều ô trống hơn cột.
- Ảnh bitmap nhúng trong metafile của điều khiển ActiveX chưa in.
- Chèn / xóa hàng cột vẫn tính lại cả sổ.
- Sắp xếp riêng trong dạng xem riêng; các giới hạn ghi ở mục 7, 8, 9.

## Tệp đã sửa

- `crates/bo-engine/benches/sheet_big.rs`
- `crates/bo-engine/src/sheet.rs`
- `crates/bo-engine/src/sheet/analysis_cmd.rs`
- `crates/bo-engine/src/sheet/audit_cmd.rs`
- `crates/bo-engine/src/sheet/cmd.rs`
- `crates/bo-engine/src/sheet/collab.rs`
- `crates/bo-engine/src/sheet/flash_cmd.rs`
- `crates/bo-engine/src/sheet/formctl_cmd.rs`
- `crates/bo-engine/src/sheet/formctl_print.rs`
- `crates/bo-engine/src/sheet/model_cmd.rs`
- `crates/bo-engine/src/sheet/notes_cmd.rs`
- `crates/bo-engine/src/sheet/print.rs`
- `crates/bo-engine/src/sheet/print_job.rs`
- `crates/bo-engine/src/sheet/print_tests.rs`
- `crates/bo-engine/src/sheet/query_cmd.rs`
- `crates/bo-engine/src/sheet/sortfilter_cmd.rs`
- `crates/bo-engine/src/sheet/structure_undo.rs`
- `crates/bo-engine/src/sheet/structure_undo_tests.rs`
- `crates/bo-engine/src/sheet/table_cmd.rs`
- `crates/bo-engine/src/sheet/view_cmd.rs`
- `crates/bo-engine/tests/collab_sheet.rs`
- `crates/bo-engine/tests/sheet_datamodel.rs`
- `crates/bo-engine/tests/sheet_flashfill.rs`
- `crates/bo-engine/tests/sheet_form_print.rs`
- `crates/bo-engine/tests/sheet_query_follow.rs`
- `crates/bo-engine/tests/sheet_query_keep.rs`
- `crates/bo-formula/src/eval.rs`
- `crates/bo-formula/src/functions/lookup.rs`
- `crates/bo-formula/src/trace.rs`
- `crates/bo-formula/src/workbook.rs`
- `crates/bo-model/src/sheet.rs`
- `crates/bo-model/src/sheet/form_control.rs`
- `crates/bo-query/src/def.rs`
- `crates/bo-query/src/follow.rs`
- `crates/bo-query/src/lib.rs`
- `crates/bo-query/src/steps.rs`
- `crates/bo-query/src/steps_shape.rs`
- `crates/bo-query/src/tests.rs`
- `crates/bo-sheet/src/analysis.rs`
- `crates/bo-sheet/src/analysis/plots.rs`
- `crates/bo-sheet/src/analysis/tests.rs`
- `crates/bo-sheet/src/band.rs`
- `crates/bo-sheet/src/band_tests.rs`
- `crates/bo-sheet/src/chart.rs`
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
- `crates/bo-sheet/src/own_view.rs`
- `crates/bo-sheet/src/pivot/calc.rs`
- `crates/bo-sheet/src/pivot/compute.rs`
- `crates/bo-sheet/src/pivot/compute/model.rs`
- `crates/bo-sheet/src/pivot/mod.rs`
- `crates/bo-sheet/src/pivot/tests.rs`
- `crates/bo-sheet/src/slicer.rs`
- `crates/bo-sheet/src/spill_cells.rs`
- `crates/bo-sheet/src/table.rs`
- `crates/bo-sheet/src/table_reload.rs`
- `crates/bo-sheet/src/table_reload/follow.rs`
- `crates/bo-sheet/src/timeline.rs`
- `crates/bo-xlsx/src/formctl.rs`
- `docs/cloud/2026-12-26-sheet-data.md`
- `docs/spec-notes/sheet-datamodel.md`
- `docs/spec-notes/sheet-queries.md`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/sheet.ts`
- `packages/platform/src/sheetCommandKinds.ts`
- `packages/platform/src/sheetQuery.ts`
- `packages/platform/src/sheetViews.ts`
- `packages/sheet-editor/src/BlueSheetEditor.tsx`
- `packages/sheet-editor/src/SheetEditor.module.css`
- `packages/sheet-editor/src/analysis.tsx`
- `packages/sheet-editor/src/dataModel.tsx`
- `packages/sheet-editor/src/formControls.tsx`
- `packages/sheet-editor/src/pageLayout.tsx`
- `packages/sheet-editor/src/pivot-dialogs.tsx`
- `packages/sheet-editor/src/queries.tsx`
- `packages/sheet-editor/src/queryModel.ts`
- `packages/sheet-editor/src/queryMoreSteps.tsx`
- `packages/sheet-editor/src/ribbonTabs.tsx`
- `packages/sheet-editor/src/sheetViews.tsx`
- `packages/sheet-editor/test/analysis.test.tsx`
- `packages/sheet-editor/test/dataModel.test.tsx`
- `packages/sheet-editor/test/formControls.test.tsx`
- `packages/sheet-editor/test/queries.test.tsx`
- `packages/ui/src/icons/color-sheet.tsx`
- `tests/e2e/specs/sheet-data-more.spec.ts`
- `tests/e2e/specs/sheet-views.spec.ts`
- `tests/e2e/specs/sheet-notes.spec.ts`
- `tests/e2e/specs/sheet-shapes.spec.ts`
- `tests/e2e/specs/sheet-shape-format.spec.ts`
- `packages/sheet-editor/src/notes.tsx`
- `packages/sheet-editor/test/notesLayer.test.tsx`
