# Ngôn ngữ giao diện và khả năng tiếp cận (web, Tauri) — 2026-12-26

## Đã làm
- **BlueSheet tiếng Anh dùng dấu thập phân kiểu Việt**: trang web gửi `en`, engine chỉ nhận `en-US` nên rơi về vi-VN; bản Tauri
  không đặt locale nên luôn là vi-VN. `set_locale` nay chỉ xét phần ngôn ngữ; `setUiLanguage` có thêm `numbers`.
- Nhãn engine tự sinh (tổng của bảng, tổng phụ, phân tích, Solver, timeline, biểu đồ sheet) theo ngôn ngữ giao diện, không theo
  dấu phân cách hay kiểu ngày của hệ thống (`Locale::vietnamese_names`).
- **Khối dựng sẵn của BlueDoc** có bản tiếng Anh (`library_en.rs`): tên, mô tả, chữ giữ chỗ. Đoạn văn bản hành chính giữ nguyên nội
  dung, chỉ dịch tên. `buildingBlocks` / `expandAutoText` có thêm `language`; không gửi thì như cũ (tiếng Việt).
- **BlueSheet, BlueSlide đổi được ngôn ngữ** ở File › Options (trước đây chỉ BlueDoc có), lựa chọn được nhớ.
- Mã lỗi engine (`noTable`, `badColor`…) hiện thành câu ở cả hai ngôn ngữ (`engineErrors.*`, `engineErrorText`).
- Vỏ ứng dụng mặc định tiếng Anh: `index.html`, manifest PWA, mô tả loại tệp Tauri, trang đăng nhập xong (Anh trước, Việt sau).
- `editor-sdk`: thiếu `lang` thì là `en-US` (trước là `vi-VN`). **Host nhúng muốn tiếng Việt phải truyền `lang`.**
- Sửa 3 mục còn tiếng Anh trong `vi-VN.json`, 3 mục lẫn tiếng Việt trong `en-US.json`.

## Kiểm thử mới
- `packages/ui/test/ui-language.test.ts`: chặn chữ Việt trong mã giao diện (danh sách cho phép có lý do), khoá thiếu, mục chưa dịch.
- `tests/e2e/specs/ui-language.spec.ts`: mở ba ứng dụng ở hai ngôn ngữ, đi qua tab, menu, hộp thoại, màn hình File.
- `packages/i18n/test/engine-errors.test.ts`; `table_cmd::tests::{a_language_tag_without_a_region_selects_the_locale,
  generated_labels_follow_the_interface_language}`; `library_en::tests::*`; `building_blocks::library_follows_the_language_of_the_interface`.
- Giới hạn: test nguồn không bắt được chuỗi tiếng Anh viết cứng; E2E chỉ bắt chữ của ngôn ngữ kia có trong tệp locale.

## Lỗi thấy ở vùng không được sửa
- **Biểu đồ BlueSlide** luôn vẽ theo locale Việt (`crates/bo-pptx/src/render.rs`, `Locale::default()`; cả
  `slide_edit/chart_source.rs`): giao diện tiếng Anh vẫn có số `1.234,5` và chú giải thác nước "Tăng/Giảm/Tổng".
- Câu dự phòng của biểu đồ mở rộng ghi vào tệp bằng tiếng Việt (`CHARTEX_FALLBACK`): thuộc định dạng lưu, không đổi.

## Máy chủ (chỉ liệt kê, không build được ở đây)
- `Sessions/CommentMentions.cs:148-149`: thông báo nhắc tên / giao việc chỉ có tiếng Việt.
- `Sessions/SessionService.cs:393`: tên bản sao xung đột có hậu tố "(xung đột - …)".
- `BlueAdminText.cs` đã có đủ hai ngôn ngữ; ví dụ trong `openapi.v1.json` dùng dữ liệu tiếng Việt.

## Chưa kiểm
- Bản Tauri chưa build / chạy; `apps/native-win` không đụng tới (số vẫn theo `BLUEOFFICE_SHEET_LOCALE`, mặc định vi-VN).
- Chi tiết lỗi của hệ thống hay thư viện (mạng, chứng thư…) vẫn hiện nguyên văn tiếng Anh trong giao diện tiếng Việt.

## Kết quả
- `a11y.spec.ts` (3) và `a11y-keyboard.spec.ts` (3): xanh, không có vi phạm nào phải sửa. `ui-language.spec.ts`: 9/9.
- `file-backstage.spec.ts:26` đỏ khi máy không đặt `LANG` (tên tệp có dấu thành "download"), xanh với `LC_ALL=C.UTF-8`: do môi trường.
- `slide.test.tsx` ("Ghi chú 2") đỏ một lần khi máy quá tải, chạy lại riêng xanh 41/41.
- Hộp thoại E2E đã đọc: BlueDoc 9–11, BlueSheet 9–10, BlueSlide 6; hộp thoại nằm trong menu hoặc cần chọn đối tượng thì chưa.

## Tệp đã sửa
- `apps/desktop/index.html`
- `apps/desktop/src-tauri/src/oidc_cmds.rs`
- `apps/desktop/src-tauri/tauri.bluesheet.conf.json`
- `apps/desktop/src-tauri/tauri.blueslide.conf.json`
- `apps/desktop/src-tauri/tauri.conf.json`
- `apps/desktop/src/main.tsx`
- `apps/web/index.html`
- `apps/web/public/manifest.webmanifest`
- `apps/web/src/main.tsx`
- `crates/bo-engine/src/blocks/library_en.rs`
- `crates/bo-engine/src/blocks/mod.rs`
- `crates/bo-engine/src/sheet.rs`
- `crates/bo-engine/src/sheet/analysis_cmd.rs`
- `crates/bo-engine/src/sheet/cmd.rs`
- `crates/bo-engine/src/sheet/slicer_cmd.rs`
- `crates/bo-engine/src/sheet/solver_cmd.rs`
- `crates/bo-engine/src/sheet/table_cmd.rs`
- `crates/bo-engine/src/sheet/table_cmd_tests.rs`
- `crates/bo-engine/tests/building_blocks.rs`
- `crates/bo-sheet/src/chart.rs`
- `crates/bo-sheet/src/chart/map.rs`
- `crates/bo-sheet/src/numfmt/locale.rs`
- `crates/bo-sheet/src/outline.rs`
- `crates/bo-sheet/src/render.rs`
- `docs/cloud/2026-12-26-ui-language.md`
- `packages/editor-sdk/src/host.ts`
- `packages/editor-sdk/test/sdk.test.ts`
- `packages/editor/src/BlueEditor.tsx`
- `packages/editor/src/BuildingBlocks.tsx`
- `packages/i18n/src/engineErrors.ts`
- `packages/i18n/src/index.ts`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/i18n/test/engine-errors.test.ts`
- `packages/platform/src/buildingBlocks.ts`
- `packages/platform/src/sheet.ts`
- `packages/sheet-editor/src/BlueSheetEditor.tsx`
- `packages/slide-editor/src/BlueSlideEditor.tsx`
- `packages/ui/test/ui-language.test.ts`
- `tests/e2e/specs/ui-language.spec.ts`

