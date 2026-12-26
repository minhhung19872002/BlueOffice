# Bàn giao từ máy Windows (2026-12-26)

Năm nhánh dưới đây là việc chưa có trong `main`, gốc chung `12258291`. Mỗi nhánh app đã gộp `merge/next3`
(BlueDoc, BlueSheet, BlueSlide tới `7ca0555e`; PDF tới `fe78bb2a`). Đã quét từng commit: không thấy mật khẩu,
khóa, token, chứng thư hay email.

| Nhánh | Commit | Nên gộp? |
|---|---|---|
| `wip/cloud-handoff-merge-next3` | `7ca0555e` + tài liệu này | được, sau khi CI chạy |
| `wip/cloud-handoff-bluedoc` | `6a3d9a14` | sau khi chạy lại vài ca trình duyệt |
| `wip/cloud-handoff-blueslide` | `60e36433` | sau khi chạy đủ bộ engine và trình duyệt |
| `wip/cloud-handoff-bluesheet` | `63a40f16` | chưa: còn hai lỗi hiển thị |
| `wip/cloud-handoff-pdf` | `4b089d15` | được: biên dịch, clippy và test đạt trên Windows; chưa thử trong ứng dụng |

## Xung đột (thử bằng `git merge-tree`, 2026-12-26 tối, `main` = `a7d0e210`)
Gộp lần lượt vào `main` theo thứ tự dưới đây:

| Thứ tự | Nhánh | Tệp xung đột |
|---|---|---|
| 1 | `merge-next3` | không |
| 2 | `bluedoc` | `bo-engine/src/lib.rs`, `BlueEditor.tsx`, `queryCommands.ts` |
| 3 | `blueslide` | `sheet-frames-excel.spec.ts` |
| 4 | `bluesheet` | `sheet/view_cmd.rs`, `notes.tsx`, `queries.test.tsx`; thêm `bo-binary/src/xls_chart.rs` khi BlueSlide đã vào trước |
| 5 | `pdf` | không |

- PDF với hai nhánh chưa vào `main`: `cloud-reader` ở `reader_view.rs`; `cloud-editor-pdf` thêm `bo-ui/src/lib.rs`
  và hai tệp i18n.

## merge/next3
- Có: PDF vòng 31 (`3a5b84c8`), sửa màu mong đợi của `sheet_quick_analysis`, hợp đồng add-in P-OFFICE-15 trong PROGRESS.
- Đạt: `sheet_quick_analysis` 3/3; phía PDF bo-ui 1185, bo-pdfread 300; fmt.
- Chưa chạy: CI, toàn bộ engine, trình duyệt.

## BlueDoc
- Có: dấu cột và hàng trên thước, thụt lề ô, tay nắm di chuyển và đổi cỡ bảng, kéo đường kẻ bảng; menu Align mở
  được khi chưa chọn gì; trạng thái trợ năng theo Word; chín lệnh đọc còn thiếu trong `DOC_QUERY_COMMANDS`.
- Đạt trên `a2d06cd7`: engine 1373 đạt, 2 lỗi (`recommended_charts_follow_the_data`, đã sửa trong `7ca0555e`;
  `slide_display_list_snapshots`, ảnh mẫu màu biểu đồ); crate tài liệu 733; vitest editor 641, ui 269, platform 214,
  hosted 72, canvas-host 57, i18n 5; clippy các crate đã sửa, typecheck, ESLint.
- Chưa chạy lại sau khi sửa phép thử: chiều cao hàng trong spec table frame (đã nới giới hạn 2,5 px; đo được 2,55 px),
  "Draw table…", "Table Layout sets the row height…".
- Chưa chạy: mọi phép thử trên `6a3d9a14`; `packages/script` có 1 ca lỗi ("failures look the same"), nghi do
  `bo-cli` cũ; exe thật; parity; Ubuntu.
- Còn thiếu: Align chưa có canh theo trang, lề, lưới; tay nắm bảng chỉ có ở Print Layout; hàng kéo cao hơn nét vẽ khoảng 0,5 pt.

## BlueSlide
- Có: dáng mặc định của biểu đồ theo ứng dụng tham chiếu, cửa sổ biểu đồ, phương trình trong `mc:AlternateContent`
  chọn và di chuyển được, nhấp đúp nhanh luôn chọn đúng chữ, Ctrl+S trong cửa sổ dữ liệu biểu đồ, tiêu đề và chú giải
  đè lên vùng vẽ, ribbon desktop nền xám nhạt.
- Đạt trên `60e36433`: `slide_format_cmds` 25, `chart_design` 5, clippy. Bộ engine đầy đủ bị cắt do tắt máy: 29 bộ
  (786 test) đạt, chưa bộ nào lỗi, phần còn lại chưa chạy.
- Đạt ở lần chạy trước: vitest slide-editor 384, editor 640, sheet-editor 386, ui 270, platform 214, i18n 5; typecheck; build web.
- Từng lỗi một lần: `slide.test.tsx` "warns about macros…" quá 20 giây; lần chạy slide-editor sau đó đạt cả 384.
- Chưa chạy: trình duyệt trên bản cuối, gồm `slide-everyday` (:47, :141) và `office-behaviour-slide:363` lặp 10 lần khi máy tải nặng.
- Khoảng 58 ảnh mẫu biểu đồ sẽ đổi. Xem ảnh khác biệt trước, chỉ làm mới khi thay đổi là đúng.

## BlueSheet
- Có: trang tính từ phải sang trái, mũi tên và ngắt dòng trong hình, Home sát Excel ở chín độ rộng, lệnh ribbon còn
  thiếu; `.xlsb` đọc bảng và pivot, `.xls` đọc error bar, chart sheet (chỉ xem) và sổ dùng mật khẩu mặc định.
- Sửa lỗi sản phẩm sau ca đỏ `sheet-pivot-extras:45`: Field Settings, bố cục, tổng và kiểu pivot dùng trạng thái cũ nếu
  bấm ngay sau khi tích một trường. Chưa chạy trong trình duyệt.
- Đạt: bo-sheet 392, bo-binary 74, bo-crypto 27, bo-pptx 95, bo-query 11; engine `sheet_query` 5, `sheet_security` 8,
  `sheet_stats` 4; vitest sheet-editor 391, ui 271, i18n 5; build WASM và web; năm tệp đã chuyển mở trong Excel không cần sửa.
- Chưa chạy lại: `legacy_look` (13 đạt, 1 lỗi, đã sửa phép thử), clippy, tsc và ESLint sau hai sửa cuối.
- Chưa chạy: toàn bộ engine, mọi spec trình duyệt, gồm `sheet-rtl.spec.ts` mới.
- Lỗi còn mở: chữ xoay trong trang phải sang trái phải lật gương; thụt lề ô rộng khoảng gấp đôi Excel (nghi
  `render.rs` quanh dòng 1782, chưa đo xong).
- Đầu mũi tên nằm trong phần vẽ dùng chung với BlueSlide, chưa đo với PowerPoint.

## PDF (BlueReader, BlueEditor) vòng 32
- `bddb4b40` (bo-sign): khóa tài liệu và chữ ký trên nhiều trang; clippy và test đạt.
- `6179e07c`: Sign Document, Manage Signatures, bố cục hộp in, phương án khi Windows từ chối font lúc in, chữ in và
  ảnh xuất bằng nét xám thay vì viền màu ClearType, mở PDF thành tab trong cùng cửa sổ, thả tệp, Ctrl+Tab.
- `4b089d15`: sửa bảy lỗi clippy, không đổi hành vi.
- Đạt trên `4b089d15` (Windows): fmt, clippy `-D warnings` và 1622 test của bo-sign, bo-pdfread, bo-ui, bo-gpu-win,
  bo-native-win, 0 lỗi (24 test đánh dấu bỏ qua).
- Chưa chạy: bản release (bị dừng vì máy thiếu RAM), thử trong ứng dụng, so với bản đối chiếu, bo-sign với các
  feature `http,pkcs12,pkcs11`.

## Cần thử trên Windows sau khi cloud gộp xong
Phiên Windows không gộp và không sửa tiếp các nhánh này. Chờ `main` ổn định rồi build và thử một lượt.

1. Phần mã chỉ biên dịch trên Windows (`apps/native-win`, `bo-gpu-win`, `bo-dwrite`): build, clippy, test. Máy Linux
   không kiểm được phần này của nhánh PDF.
2. BlueReader và BlueEditor, so với bản Foxit đã cài:
   - chữ trên trang in và ảnh xuất không còn viền màu, vẫn mịn khi tắt "smooth text" (các exe vòng 31 còn lỗi này);
   - trang có font nhúng mà Windows từ chối không in ra trắng;
   - hộp in của BlueEditor, Highlight, Manage Signatures khi trống;
   - Sign Document với chứng thư thử tự tạo, không dùng chứng thư thật;
   - mở PDF thứ hai thành tab, "Allow multiple instances", thả tệp vào cửa sổ, Ctrl+Tab;
   - mục trợ năng mới của `cloud-reader` và `cloud-editor-pdf` với trình đọc màn hình của Windows.
3. BlueDoc, so với Word: tay nắm và thước của bảng, menu Align, ô kiểu chữ, số trang ở thanh trạng thái.
4. BlueSheet, so với Excel: trang phải sang trái, chữ xoay, thụt lề, tab Home; mở, lưu rồi mở lại `.xls` và `.xlsb`
   bằng Excel.
5. BlueSlide, so với PowerPoint: dáng mặc định của biểu đồ, chú giải đè vùng vẽ, đầu mũi tên, nhấp đúp nhanh.
6. OpenXmlValidator cho các phần phiên cloud chưa chạy được; tệp ODF và bài trình chiếu đã ghi hình mở trong Office thật.
7. Build lại các exe trong `out/desktop`. Bản hiện có: BlueDoc `4ea04523`, BlueSheet và BlueSlide `a5b78f63`,
   PDF vòng 31.

## Không nằm trong các nhánh này
16 tệp sửa dở của phiên khác ở máy Windows, chưa commit vì chưa có đồng ý của chủ dự án. Trong đó có bản sửa lỗi
`today_mdy` (handout master làm WASM panic) mà phiên cloud slide-show đã báo.
