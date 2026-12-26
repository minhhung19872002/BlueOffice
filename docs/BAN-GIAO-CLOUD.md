# Bàn giao từ các phiên cloud (2026-12-26)

Hung làm tiếp trên máy; các phiên cloud đã dừng. Việc trên máy Windows: `docs/cloud/2026-12-26-ban-giao-windows.md`
ở nhánh `wip/cloud-handoff-merge-next3`. Báo cáo chi tiết từng mảng: `docs/cloud/2026-12-26-*.md`.

## Đã vào main
| Mảng | Nhánh | Commit |
|---|---|---|
| BlueSheet dữ liệu | `wip/cloud-sheet-data` | `5a18d92a` |
| Tệp lớn, tệp hỏng | `wip/cloud-robust-perf` | `157de192` |
| BlueDoc: tab Draw, soát xét, hình | `wip/cloud-doc-draw`, `wip/cloud-doc-review`, `wip/cloud-doc-shapes` | `e7a8e322`, `a7d0e210`, `5f56d457` |
| BlueSlide trình chiếu | `wip/cloud-slide-show` | `54f25448` |
| BlueReader, BlueEditor | `wip/cloud-reader`, `wip/cloud-editor-pdf` | `4d4b3ffb`, `a52f5426` |
| ODF | `wip/cloud-odf` | `cead5f6b` |
| Việc của agent: dàn trang vòng 16, BlueSlide, PDF, giao diện Anh/Việt, CI | không có nhánh riêng | trong các commit gộp |

**Đã kiểm trên bản gộp:** test Rust 0 lỗi (4148 ở lượt cuối trên 14 crate; các crate khác đã đạt ở lượt trước và không đổi);
clippy sạch; `bo-desktop` và `bo-native-win` (đích Windows) sạch ở lượt trước lần gộp main cuối; 12 gói vitest, kiểu, ESLint,
build WASM và web đạt; test trình duyệt 680 đạt, 11 đỏ, 3 bỏ qua (xem dưới). **Chưa kiểm:** chạy exe trên Windows,
OpenXmlValidator, .NET, E2E cộng tác, so với bản tham chiếu.

## Chưa vào main
| Nhánh | Commit | Xung đột với main mới |
|---|---|---|
| `wip/cloud-agent-bluedoc` (phím, ngắt cột, PageUp/PageDown, đóng khung ký tự) | `29aaf23e` | `BlueEditor.tsx` |
| `wip/cloud-agent-bluesheet` (hàm CUBE, sao chép trang, kéo thẻ trang, outline) | `28c003b0` | 7 tệp, xem dưới |
| `wip/cloud-handoff-merge-next3` | `0a297c81` | `bo-ui/src/lib.rs`, `reader_view.rs`, hai tệp i18n |
| `wip/cloud-handoff-bluedoc` | `6a3d9a14` | như trên, thêm `bo-engine/src/lib.rs`, `BlueEditor.tsx`, `queryCommands.ts` |
| `wip/cloud-handoff-blueslide` | `60e36433` | như trên, thêm `SlideOverlay.tsx`, `copy-in-flight.spec.ts`, `sheet-frames-excel.spec.ts` |
| `wip/cloud-handoff-bluesheet` | `63a40f16` | như trên, thêm `sheet/view_cmd.rs`, `notes.tsx`, `queries.test.tsx` |
| `wip/cloud-handoff-pdf` | `6179e07c` | như trên, thêm `bo-pdfread/src/edit.rs` |

**Thứ tự nên gộp:** `handoff-merge-next3` trước (giải một lần phần PDF và i18n mà cả năm nhánh cùng đụng), rồi
`handoff-bluedoc`, `agent-bluedoc`, `handoff-blueslide`, `handoff-bluesheet`, `agent-bluesheet`, `handoff-pdf`.

### Cách giải đã biết
- `en-US.json`, `vi-VN.json`: gộp theo khoá, sau đó chạy test i18n.
- `reader_view.rs` (tìm chữ): `Some(r) => r.text.layer().find_with(&query, case, whole, marks)`.
- `name()` trong `bo-docx` nay trả `&[u8]`: bỏ `.as_slice()` ở chỗ gọi cũ.
- `sheet-pivot-extras:45` và Field Settings đã sửa ở `handoff-bluesheet`; `DOC_QUERY_COMMANDS` cần thêm `encloseInfo`.
- `agent-bluesheet` (đã đọc, chưa biên dịch bản gộp):
  - `bo-engine/src/sheet.rs`: `structural()` lấy bản main (`structure_undo`); nhánh "nested undo group" gồm đủ `Group`,
    `Light`, `Structure`, `Cols`. `sheet/cmd.rs`: lấy bản main (`self.shift_cells`).
  - `datamodel/mod.rs`: giữ cả `check` và `cube`. `formula.rs`: gộp import; vòng nạp công thức lấy bản main, gọi
    `keeps_saved_result(cell, &t, cube)`.
  - `ops.rs`: gộp import, `shift_cells` lấy bản main, bỏ `splits_array` (main có `Shift::blocked`); `row_set` gọi
    `move_sheet_content(ws, RefShift::new(…).into(), adj)`; `adjust_formulas_with` nhận `&change.sheet`; vùng công thức
    mảng do `spill_cells::shift_arrays` dời, chỉ thêm việc dời vùng công thức chia sẻ.
  - `outline.rs`: dùng `locale.vietnamese_names()`. `BlueSheetEditor.tsx`: giữ cả hai bên.
  - Chạy lại `sheet_array_formulas`, `structure_undo_tests`, `light_undo_tests`; E2E `sheet-tabs-drag` chưa chạy lần nào.

## Test đỏ hoặc chập chờn đã biết
Trên máy cloud, bản gộp và main `a7d0e210` chạy lặp đều đỏ hoặc chập chờn ở cùng các ca này:

| Ca | Bản gộp | main cũ | Ghi chú |
|---|---|---|---|
| `ribbon-labels` "Table styles and style options…" | 3/3 | 3/3 | ô "bandedRows" không đổi ngay khi bấm; mới đỏ từ đợt BlueDoc hai |
| `paste` "BlueSlide: paste options for copied shapes" | 3/3 | 3/3 | chưa rõ |
| `slide-rich` "bolds part of a shape text…" | 3/3 | 3/3 | chưa rõ |
| `office-behaviour-doc` "font size: Ctrl+]…" | 2/3 | 3/3 | nghi `growStep` tính từ cỡ cũ khi lệnh trước chưa xong |
| `ribbon-labels` "Block selection…" | 2/3 | 3/3 | đã sửa ở `agent-bluedoc` |
| `ribbon-labels` "Go To…" | 1/3 | 2/3 | chưa rõ |
| `sheet-pivot-extras` "typed dates…" | 1/3 | 2/3 | đã sửa ở `handoff-bluesheet` |
| `paste` "a pasted web address…" | 1/3 | 1/3 | chập chờn |
| `office-behaviour-slide` "F12 opens Save as…" | 5/8 | 3/12 | test đọc phần trăm trước khi ngăn Comments mở xong |
| `smartart-design` "BlueDoc: text pane…" | 0/15 | 1/15 | chập chờn: ô chữ mất phần vừa gõ, cần xem có phải lỗi sản phẩm |
| `slide-everyday` "typing with nothing selected…" | 0/3 | 0/3 | đỏ một lần khi máy tải nặng |

Từng đỏ ở lượt trước, đạt ở lượt cuối: `doc-features:51`, `fields-controls:27` và `:87`, `office-behaviour-doc` "a drag past…" và
"line spacing…", `ribbon-labels` "Font set as default…" (đã sửa thêm ở `agent-bluedoc`), `sheet-binary:66`,
`sheet-grid-feel:404`, `slide-everyday` "a double-click at any speed…" (đã sửa thêm ở `handoff-blueslide`).

- CI: job .NET đỏ vì thiếu secret `BLUEID_PACKAGES_TOKEN` (token chỉ có `read:packages`; đặt ở Settings → Secrets and
  variables → Actions). Job Fidelity đỏ vì ảnh mẫu biểu đồ: 61 ảnh cần Hung xem và duyệt.

## Phải thử trên Windows
- BlueReader, BlueEditor: mở tệp, tìm, chú thích, biểu mẫu, ký, in, trình đọc màn hình. Cloud chỉ chạy test không giao
  diện và clippy cho đích Windows, chưa chạy exe.
- BlueDoc, BlueSheet, BlueSlide native và bản Tauri: khởi động, mở, lưu, in, ngôn ngữ giao diện Anh/Việt.
- Mở trong Word, Excel, PowerPoint bản sao của tệp do các mảng sau ghi: nét mực và hình của BlueDoc, tham chiếu nguồn
  dữ liệu, truy vấn của BlueSheet, hiệu ứng của BlueSlide, ký tự đóng khung. Chưa so với bản tham chiếu.
- `pnpm fidelity` (OpenXmlValidator) và `dotnet test`: máy cloud không có SDK phù hợp.
- Phép đo tốc độ desktop.

## Việc còn lại
- Dàn trang: bản vá gạch nối `docs/cloud/2026-12-26-hyphenation.patch` để riêng, cần đo với `BO_HYPHEN_REF` rồi mới áp.
- Tệp hỏng: `ptCount` biểu đồ khổng lồ vẽ khoảng 18 giây; giới hạn mảng 2^25 ô trả `#NUM!`, chưa so với Excel; đề xuất
  `Cell.formula` thành `Box` (152 xuống 72 byte).
- BlueReader: điền biểu mẫu lớn còn chậm.
- BlueDoc: trường EQ lưu dạng trường phức không được vẽ khi mở; Tìm lệnh bỏ qua Enter bấm trước khi danh sách hiện.
- Khoảng 70 spec E2E nghe `filechooser` quá muộn, có thể chập chờn trên máy chậm.
- `editor-sdk`: ngôn ngữ mặc định nay là `en-US`; nơi nhúng muốn tiếng Việt phải truyền `lang`.
- Tuỳ mảng: mục "Còn lại" trong từng báo cáo `docs/cloud/2026-12-26-*.md`.
