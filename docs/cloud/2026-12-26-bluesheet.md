# BlueSheet — vòng song song 2026-12-26

Nhánh `worktree-agent-a8e77f9a403159524`, gốc `12258291`.

## Đã làm

1. **Hiệu năng (1 048 575 hàng)**: Advanced Filter tại chỗ, Subtotal. Nguyên nhân: mỗi hàng chèn / xoá
   là một lượt duyệt cả sổ, cộng ảnh chụp hoàn tác cả sổ và nạp lại bộ tính. Nay chèn / xoá cả tập hàng
   trong một lượt (`RowSet`, `insert_row_set`, `delete_row_set`), hoàn tác nhẹ, mức dàn ý theo đoạn.
   Subtotal kiểm tra trước khi sửa (`tooManyRows`), không còn xoá hàng rồi mới báo lỗi.
   Kiểm thử: `row_sets_equal_single_changes`, so với cách tính ngây thơ ở `advfilter_tests.rs`,
   `outline/tests.rs`, `light_undo_tests.rs`.

   | Ca, máy dùng chung có tải nền, 2 lần chạy | Trước: lệnh / hoàn tác | Sau: lệnh / hoàn tác |
   |---|---|---|
   | `advancedFilter` tại chỗ | 7,46 · 6,95 s / 0,26 · 0,23 s | **0,60 · 0,52 s** / 0,27 · 0,25 s |
   | `subtotal` (6 nhóm) | 10,41 · 10,74 s / 2,76 · 2,84 s | **4,32 · 5,59 s** / 3,47 · 3,38 s |

   Hoàn tác Subtotal chậm hơn khoảng 0,6 s. Hai bên chạy ở hai thời điểm khác nhau, không xen kẽ. Bản
   "trước" dựng khi thư mục target chung chưa tách theo worktree, nên không chắc tuyệt đối mọi crate đều từ
   mã gốc; số của nó cùng cỡ với số đã ghi (9,6 s và 12,2 s).
2. **Kéo chọn qua mép lưới tự cuộn** khi con trỏ đứng yên (chọn, tô, di chuyển, đầu đề), nhanh hơn khi xa
   hơn. Web `dragScroll.ts` (`dragScroll.test.ts`), native `drag_tick`
   (`a_drag_resting_past_the_edge_goes_on_scrolling`, `a_fill_drag_past_the_edge_scrolls_too`).
3. **Cột tự nới khi gõ số**: chỉ số gõ tay; không nới cột người dùng đã đặt độ rộng, chữ, công thức, ô gộp,
   ô xoay / thu nhỏ. Cùng một bước hoàn tác với ô. `sheet_typed_width.rs`.
4. **Trang tính**: lệnh `copySheet` + hộp thoại Di chuyển hoặc sao chép, Ctrl+kéo thẻ, ẩn / hiện ở menu thẻ,
   F11 (biểu đồ trên trang riêng, một bước hoàn tác), hộp tên `3R x 2C` khi đang kéo. `sheet_copy_sheet.rs`,
   `move_or_copy_makes_a_copy_before_the_chosen_sheet`, `f11_puts_a_chart_on_its_own_sheet`,
   E2E `sheet-tabs-drag.spec.ts`. Native đã có sẵn ẩn / hiện và `3R x 2C`.
   **Sửa lỗi**: đổi tên trang không sửa công thức nhắc tên trang; xoá trang để lại tham chiếu cũ thay vì
   `#REF!` và không dời phạm vi của tên cục bộ.
5. **Hàm `[p]`** chỉ còn nhóm CUBE. CUBEMEMBER, CUBEVALUE, CUBESET, CUBESETCOUNT, CUBERANKEDMEMBER nay tính
   trên mô hình dữ liệu của chính sổ (`"ThisWorkbookDataModel"`): `cube_functions_read_the_data_model`.
   Kết nối khác vẫn giữ giá trị đã lưu. Ví dụ trong test tự viết theo cú pháp công bố, không phải số liệu
   mẫu của tài liệu. CUBEKPIMEMBER và CUBEMEMBERPROPERTY vẫn `[p]` (mô hình không có KPI, thuộc tính).
6. **Công thức mảng Ctrl+Shift+Enter**: engine và web đã có. Thêm cho native
   (`ctrl_shift_enter_enters_an_array_formula_over_the_selection`). **Sửa lỗi**: khối mảng nay dời theo khi chèn /
   xoá hàng, cột, ô; thao tác cắt đôi khối bị từ chối (`arrays_move_with_their_cells_and_are_not_split`).

## Hạn chế

- Subtotal vẫn 4–6 s trên 1 triệu hàng.
- Sao chép trang không mang theo: slicer, timeline, ActiveX, SmartArt, đối tượng OLE, ảnh đầu / chân trang.
  Trang biểu đồ và trang macro không sao chép được.
- Native báo "part of an array" bằng tiếng Anh thô.
- Tập CUBE nhận `.Children`, `.Members`, danh sách trong ngoặc nhọn; không có hàm MDX khác.

## Chưa kiểm

- E2E `sheet-tabs-drag.spec.ts` (4 ca) **đã viết nhưng chưa chạy lần nào**; chưa `build:wasm`. Vì vậy giao diện
  web của kéo cuộn, menu thẻ, F11, `3R x 2C` và nới cột chưa được thử trong trình duyệt. Chưa chạy a11y cho hai
  hộp thoại mới.
- `platform`: `parity.test.ts`, `sheetStats.test.ts` và 4 lỗi typecheck cần gói WASM; chưa chạy lại.
- clippy: chưa có kết quả đúng (điều phối chạy lúc gộp).
- `sheet::` của bo-engine (210 test) và `collab_sheet`, `sheet_security`, `sheet_desktop_rules`, `sheet_limits`,
  `sheet_ref_shift`, `sheet_datamodel`, `command_names` xanh trước lần sửa cuối (ngưỡng nới cột 1,5 pt trong
  `widen_for_typed`); sau đó chỉ chạy lại 4 tệp test nêu dưới, bo-sheet và bo-ui.
- Cộng tác: chưa có test riêng cho độ rộng cột tự nới và `copySheet`. Tệp có trang sao chép mới chỉ mở lại bằng
  chính engine, chưa qua OpenXmlValidator.
- Hành vi nới cột, F11, CUBE theo tài liệu công khai, chưa so với ứng dụng tham chiếu.

## Lỗi thấy ở vùng không được sửa

Không ghi nhận lỗi nào.

## Kết quả lệnh

Mọi lệnh Rust dùng thư mục target chung với `RUSTC_WORKSPACE_WRAPPER` riêng của worktree.

- `cargo test -p bo-formula --lib shift`: 1 xanh (`row_sets_equal_single_changes`)
- `cargo test -p bo-sheet --lib`: 396 xanh
- `cargo test -p bo-engine --lib sheet::`: 210 xanh
- `cargo test -p bo-engine --test sheet_typed_width --test sheet_copy_sheet --test sheet_cube --test sheet_array_formulas`: 3 + 4 + 3 + 5 xanh
- `cargo test -p bo-ui --lib sheet_`: 133 xanh, 5 bỏ qua sẵn có (đo thời gian)
- vitest: sheet-editor 391, ui 269, i18n 5 xanh; platform 207 xanh, 2 tệp không nạp được (thiếu WASM)
- `tsc` sheet-editor, ui, i18n sạch; eslint và prettier các tệp đã sửa sạch

## Tệp đã sửa

- `crates/bo-engine/src/sheet.rs`
- `crates/bo-engine/src/sheet/cmd.rs`
- `crates/bo-engine/src/sheet/datatools_cmd.rs`
- `crates/bo-engine/src/sheet/light_undo.rs`
- `crates/bo-engine/src/sheet/light_undo_tests.rs`
- `crates/bo-engine/src/sheet/model_cmd.rs`
- `crates/bo-engine/src/sheet/shapes_copy.rs`
- `crates/bo-engine/src/sheet/sheets_cmd.rs`
- `crates/bo-engine/tests/sheet_array_formulas.rs`
- `crates/bo-engine/tests/sheet_copy_sheet.rs`
- `crates/bo-engine/tests/sheet_cube.rs`
- `crates/bo-engine/tests/sheet_typed_width.rs`
- `crates/bo-formula/src/functions/cube.rs`
- `crates/bo-formula/src/functions/mod.rs`
- `crates/bo-formula/src/lib.rs`
- `crates/bo-formula/src/provider.rs`
- `crates/bo-formula/src/shift.rs`
- `crates/bo-formula/src/workbook.rs`
- `crates/bo-sheet/src/advfilter.rs`
- `crates/bo-sheet/src/advfilter_tests.rs`
- `crates/bo-sheet/src/calc.rs`
- `crates/bo-sheet/src/datamodel/cube.rs`
- `crates/bo-sheet/src/datamodel/mod.rs`
- `crates/bo-sheet/src/filter.rs`
- `crates/bo-sheet/src/formula.rs`
- `crates/bo-sheet/src/lib.rs`
- `crates/bo-sheet/src/live.rs`
- `crates/bo-sheet/src/ops.rs`
- `crates/bo-sheet/src/outline.rs`
- `crates/bo-sheet/src/outline/tests.rs`
- `crates/bo-sheet/src/rowcol.rs`
- `crates/bo-sheet/src/sheets.rs`
- `crates/bo-sheet/src/table.rs`
- `crates/bo-sheet/src/typed_width.rs`
- `crates/bo-ui/src/sheet_dataforms.rs`
- `crates/bo-ui/src/sheet_form.rs`
- `crates/bo-ui/src/sheet_tabs.rs`
- `crates/bo-ui/src/sheet_view.rs`
- `crates/bo-ui/src/sheet_window.rs`
- `crates/bo-ui/src/sheet_window_tests.rs`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/sheet.ts`
- `packages/platform/src/sheetCommandKinds.ts`
- `packages/sheet-editor/src/BlueSheetEditor.tsx`
- `packages/sheet-editor/src/dragScroll.ts`
- `packages/sheet-editor/src/homeFormat.ts`
- `packages/sheet-editor/src/sheetTabs.tsx`
- `packages/sheet-editor/test/dragScroll.test.ts`
- `packages/sheet-editor/test/homeFormat.test.ts`
- `packages/ui/src/contextMenus.ts`
- `tests/e2e/specs/sheet-tabs-drag.spec.ts`
- `docs/perf/sheet-perf.md`
- `docs/cloud/2026-12-26-bluesheet.md`
